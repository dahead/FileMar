//! The space views' scan on a worker (core `disk_usage::scan`): every folder below the root, complete sizes, the
//! largest files per folder and the rest summed up; other file systems are counted as a folder and not entered.
//! Running totals arrive about five times a second for the status bar. Started when the root changes or the list
//! is refreshed, cancelled when another starts. A change the watcher saw in the tab's folder patches that level of the
//! tree on a worker from the list's items instead (core `space::patch`); deeper changes wait for a refresh. A
//! folder that is not scanned (a server folder, search results, a virtual folder) gets a flat tree of the list's
//! items once it is read, node `k` standing for the `k`-th of them by size.

use super::super::FileList;
use super::super::receive::Async;
use super::super::scan_job::Source;
use filemar_core::disk_usage::{self, ScanProgress, UsageTree};
use filemar_core::listing::ATTR_REPARSE;
use std::sync::Arc;

/// What a scan sends back.
pub(in crate::list) enum SpaceMsg {
    Progress(ScanProgress),
    Done(Arc<UsageTree>),
}

impl FileList {
    /// Starts reading the tree below the root.
    pub(super) fn space_scan(&mut self, local: bool) {
        let (loading, stamp) = (self.is_loading(), self.built_stamp());
        let space = &mut *self.views.space;
        let sc = &mut space.scan;
        sc.restart();
        let Some(root) = space.root.clone() else { return };
        if !local {
            if loading {
                sc.set_source(None);
                return;
            }
            sc.set_source(Some(Source::List { generation: stamp }));
            let mut order = self.core.view.clone();
            order.sort_by_key(|&i| std::cmp::Reverse(self.core.listing.item(i as usize).size));
            let items = order.iter().map(|&i| {
                let it = self.core.listing.item(i as usize);
                (self.core.listing.os_name(i as usize).to_owned(), it.size, it.is_dir())
            });
            let tree = filemar_core::space::flat(root, items);
            return self.space_swap_tree(Arc::new(tree), order);
        }
        sc.set_source(Some(Source::Disk { refreshes: space.refreshes }));
        let (id, control) = sc.start();
        let (send, reader) = (self.sender(), self.core.platform.dir_reader());
        let _ = std::thread::Builder::new().name("space-scan".into()).spawn(move || {
            let mut progress = |p| send(Async::Space(id, SpaceMsg::Progress(p)));
            if let Ok(tree) = disk_usage::scan(&root, reader.as_ref(), &control, &mut progress) {
                send(Async::Space(id, SpaceMsg::Done(Arc::new(tree))));
            }
        });
    }

    /// Brings the tab's folder's level of the tree up to date with the list's items on a worker (the watcher saw a
    /// change there), scanning only subfolders that are new; without a tree or that folder in it, scans again.
    pub(super) fn space_patch(&mut self) {
        let tree = self.views.space.tree.clone();
        let Some((tree, folder)) =
            tree.and_then(|t| filemar_core::space::node_of(&t, &self.core.folder).map(|f| (t, f)))
        else {
            return self.space_scan(true);
        };
        let (id, control) = self.views.space.scan.start_patch();
        let (send, listing, reader) = (self.sender(), self.core.listing.clone(), self.core.platform.dir_reader());
        let _ = std::thread::Builder::new().name("space-patch".into()).spawn(move || {
            let mut tree = UsageTree::clone(&tree);
            let (dir, volumes) = (tree.path(folder), reader.volumes(&tree.root));
            let items = (0..listing.len()).filter(|&i| !listing.item(i).is_removed()).map(|i| {
                let it = listing.item(i);
                (listing.os_name(i), it.size, it.attrs)
            });
            let mut scan_new = |name: &std::ffi::OsStr, attrs: u32| {
                let path = dir.join(name);
                let enters = (attrs & ATTR_REPARSE == 0 && volumes.mount_points.is_empty())
                    || volumes.enters(reader.as_ref(), &path, attrs);
                enters.then(|| disk_usage::scan(&path, reader.as_ref(), &control, &mut |_| {}).ok()).flatten()
            };
            filemar_core::space::patch::patch_level(&mut tree, folder, items, &mut scan_new);
            if !control.is_cancelled() {
                send(Async::Space(id, SpaceMsg::Done(Arc::new(tree))));
            }
        });
    }

    /// The view went: its walk of the disk stops (a stopped patch is made again when it comes back).
    pub(in crate::list) fn space_leave(&mut self) {
        if self.views.space.scan.stop() {
            self.views.space.stale = true;
        }
    }

    /// A message of scan `id` arrived; one of an older scan is dropped.
    pub(in crate::list) fn set_space(&mut self, id: u64, msg: SpaceMsg) {
        if id != self.views.space.scan.run() {
            return;
        }
        match msg {
            SpaceMsg::Progress(p) => self.views.space.scan.set_progress(p),
            SpaceMsg::Done(tree) => {
                self.views.space.scan.finish();
                self.space_swap_tree(tree, Vec::new());
            }
        }
    }

    /// Shows `tree` (`flat`: the list item of each node below the root of a flat tree, else empty): the picked
    /// nodes, the keyboard focus and the folder of the sunburst's side list are found again in it by their paths (a
    /// new scan of the same root), the focus is the tab's folder, shown whole.
    fn space_swap_tree(&mut self, tree: Arc<UsageTree>, flat: Vec<u32>) {
        let old = self.views.space.tree.take();
        let path =
            |n: u32| old.as_deref().filter(|t| n != super::NONE && (n as usize) < t.nodes.len()).map(|t| t.path(n));
        let picked: Vec<_> = self.views.space.picked.iter().filter_map(|&n| path(n)).collect();
        let cursor = self.views.space.cursor.and_then(path);
        let listed = path(self.views.space.listed);
        let sp = &mut *self.views.space;
        let find = |p: &std::path::Path| filemar_core::space::node_of(&tree, p);
        sp.picked = picked.iter().filter_map(|p| find(p)).collect();
        sp.cursor = cursor.as_deref().and_then(find);
        sp.spans = filemar_core::space::Spans::new(&tree);
        sp.focus = filemar_core::space::node_of(&tree, &self.core.folder).unwrap_or(0);
        let below = |n: &u32| filemar_core::space::is_below(&tree, *n, sp.focus);
        sp.listed = listed.as_deref().and_then(find).filter(below).unwrap_or(sp.focus);
        sp.window = filemar_core::space::icicle::window_of(&sp.spans, sp.focus);
        (sp.glide.active, sp.hovered, sp.tip, sp.colors_key, sp.items_key) = (false, None, None, None, None);
        sp.hits.clear();
        sp.flat = flat;
        sp.trees += 1;
        sp.tree = Some(tree);
    }
}

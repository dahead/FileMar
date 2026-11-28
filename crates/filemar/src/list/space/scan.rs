//! The space views' scan on a worker (core `disk_usage::scan`): every folder below the root, complete sizes, the
//! largest files per folder and the rest summed up; other file systems are counted as a folder and not entered.
//! Running totals arrive about five times a second for the status bar. Started when the root changes or the list
//! is refreshed, cancelled when another starts. A change the watcher saw in the tab's folder patches that level of the
//! tree on a worker from the list's items instead (core `space::patch`); deeper changes wait for a refresh. A
//! folder that is not scanned (a server folder, search results, a virtual folder) gets a flat tree of the list's
//! items once it is read, node `k` standing for the `k`-th of them by size.

use super::super::content::IndexStamp;
use super::super::receive::Async;
use super::super::scan_job::Source;
use super::Space;
use crate::list::view_cx::ViewMut;
use filemar_fs::disk_usage::{self, ScanProgress, UsageTree};
use filemar_fs::listing::ATTR_REPARSE;
use filemar_fs::listing::ItemIx;
use std::sync::Arc;

/// What a scan sends back.
pub(in crate::list) enum SpaceMsg {
    Progress(ScanProgress),
    Done(Arc<UsageTree>),
}

impl Space {
    /// Starts reading the tree below the root.
    pub(super) fn scan(&mut self, vcx: &mut ViewMut<'_>, local: bool) {
        let (loading, stamp) = (vcx.is_loading(), vcx.built_stamp());
        self.scan.restart();
        if local || loading {
            self.forget_flat();
        }
        let sc = &mut self.scan;
        let Some(root) = self.root.clone() else { return };
        if !local {
            if loading {
                sc.set_source(None);
                return;
            }
            sc.set_source(Some(Source::List { generation: stamp }));
            let mut order = vcx.core.view().to_vec();
            order.sort_by_key(|&i| std::cmp::Reverse(vcx.core.listing.item(i).size));
            let items = order.iter().map(|&i| {
                let it = vcx.core.listing.item(i);
                (vcx.core.listing.os_name(i).to_owned(), it.size, it.is_dir())
            });
            let tree = filemar_scenes::space::flat(root, items);
            return self.swap_tree(vcx, Arc::new(tree), Some((stamp.index, order)));
        }
        sc.set_source(Some(Source::Disk { refreshes: self.refreshes }));
        let (id, control) = sc.start();
        let (send, reader) = (vcx.core.sender(), filemar_platform::current().dir_reader());
        let _ = std::thread::Builder::new().name("self-scan".into()).spawn(move || {
            let mut progress = |p| send(Async::Space(id, SpaceMsg::Progress(p)));
            if let Ok(tree) = disk_usage::scan(&root, reader.as_ref(), &control, &mut progress) {
                send(Async::Space(id, SpaceMsg::Done(Arc::new(tree))));
            }
        });
    }

    /// Brings the tab's folder's level of the tree up to date with the list's items on a worker (the watcher saw a
    /// change there), scanning only subfolders that are new; without a tree or that folder in it, scans again.
    pub(super) fn patch(&mut self, vcx: &mut ViewMut<'_>) {
        let tree = self.tree.clone();
        let Some((tree, folder)) =
            tree.and_then(|t| filemar_scenes::space::node_of(&t, vcx.core.folder()).map(|f| (t, f)))
        else {
            return self.scan(vcx, true);
        };
        let (id, control) = self.scan.start_patch();
        let (send, listing, reader) =
            (vcx.core.sender(), vcx.core.listing.clone(), filemar_platform::current().dir_reader());
        let _ = std::thread::Builder::new().name("space-patch".into()).spawn(move || {
            let mut tree = UsageTree::clone(&tree);
            let (dir, volumes) = (tree.path(folder), reader.volumes(&tree.root));
            let items = listing.ixs().filter(|&i| !listing[i].is_removed()).map(|i| {
                let it = listing.item(i);
                (listing.os_name(i), it.size, it.attrs)
            });
            let mut scan_new = |name: &std::ffi::OsStr, attrs: u32| {
                let path = dir.join(name);
                let enters = (attrs & ATTR_REPARSE == 0 && volumes.mount_points.is_empty())
                    || volumes.enters(reader.as_ref(), &path, attrs);
                enters.then(|| disk_usage::scan(&path, reader.as_ref(), &control, &mut |_| {}).ok()).flatten()
            };
            filemar_scenes::space::patch_level(&mut tree, folder, items, &mut scan_new);
            if !control.is_cancelled() {
                send(Async::Space(id, SpaceMsg::Done(Arc::new(tree))));
            }
        });
    }

    /// The view went: its walk of the disk stops (a stopped patch is made again when it comes back).
    pub(in crate::list) fn stop_walk(&mut self) {
        if self.scan.stop() {
            self.stale = true;
        }
    }

    /// A message of scan `id` arrived; one of an older scan is dropped.
    pub(in crate::list) fn receive(&mut self, vcx: &mut ViewMut<'_>, id: u64, msg: SpaceMsg) {
        if id != self.scan.run() {
            return;
        }
        match msg {
            SpaceMsg::Progress(p) => self.scan.set_progress(p),
            SpaceMsg::Done(tree) => {
                self.scan.finish();
                self.swap_tree(vcx, tree, None);
            }
        }
    }

    /// Lets a flat tree go: its nodes stand for the items of a list that is gone or being read again, so a click,
    /// key or drop on them until the next tree would act on other items.
    fn forget_flat(&mut self) {
        if self.flat.key().is_none() {
            return;
        }
        self.flat.forget();
        self.items.forget();
        (self.tree, self.cursor, self.hovered, self.tip) = (None, None, None, None);
        (self.focus, self.listed, self.list_scroll, self.glide.active) = (0, 0, 0.0, false);
        self.picked.clear();
        self.hits.clear();
    }

    /// Shows `tree` (`flat`: the list item of each node below the root of a flat tree and the items they were taken
    /// from, `None` for a scanned one): the picked
    /// nodes, the keyboard focus and the folder of the sunburst's side list are found again in it by their paths (a
    /// new scan of the same root), the focus is the tab's folder, shown whole.
    fn swap_tree(&mut self, vcx: &mut ViewMut<'_>, tree: Arc<UsageTree>, flat: Option<(IndexStamp, Vec<ItemIx>)>) {
        let old = self.tree.take();
        let path =
            |n: u32| old.as_deref().filter(|t| n != super::NONE && (n as usize) < t.nodes.len()).map(|t| t.path(n));
        let picked: Vec<_> = self.picked.iter().filter_map(|&n| path(n)).collect();
        let cursor = self.cursor.and_then(path);
        let listed = path(self.listed);
        let find = |p: &std::path::Path| filemar_scenes::space::node_of(&tree, p);
        self.picked = picked.iter().filter_map(|p| find(p)).collect();
        self.cursor = cursor.as_deref().and_then(find);
        self.spans = filemar_scenes::space::Spans::new(&tree);
        self.focus = filemar_scenes::space::node_of(&tree, vcx.core.folder()).unwrap_or(0);
        let below = |n: &u32| filemar_scenes::space::is_below(&tree, *n, self.focus);
        self.listed = listed.as_deref().and_then(find).filter(below).unwrap_or(self.focus);
        self.window = filemar_scenes::space::icicle_window_of(&self.spans, self.focus);
        (self.glide.active, self.hovered, self.tip, self.colors_key) = (false, None, None, None);
        self.items.forget();
        self.hits.clear();
        match flat {
            Some((stamp, flat)) => self.flat.set(stamp, flat),
            None => self.flat.forget(),
        }
        self.trees += 1;
        self.tree = Some(tree);
    }
}

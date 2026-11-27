//! The space views' scan on a worker (core `disk_usage::scan`): every folder below the root, complete sizes, the
//! largest files per folder and the rest summed up; other file systems are counted as a folder and not entered.
//! Running totals arrive about five times a second for the status bar. Started when the root changes or the list
//! is refreshed, cancelled when another starts. A change the watcher saw in the tab's folder patches that level of the
//! tree on a worker from the list's items instead (core `space::patch`); deeper changes wait for a refresh. A
//! folder that is not scanned (a server folder, search results, a virtual folder) gets a flat tree of the list's
//! items once it is read, node `k` standing for the `k`-th of them by size.

use super::super::FileList;
use super::super::receive::Async;
use filemar_core::control::Control;
use filemar_core::disk_usage::{self, ScanProgress, UsageTree};
use filemar_core::listing::ATTR_REPARSE;
use std::sync::Arc;

/// What a scan sends back.
pub(in crate::list) enum SpaceMsg {
    Progress(ScanProgress),
    Done(Arc<UsageTree>),
}

/// What the tree is for: read from disk (for which refresh), or taken from the list of a load.
/// `List` holds `FileList::built_stamp`: a refresh that brings other items changes it, and so do a search's hits.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Disk { refreshes: u64 },
    List { generation: (u64, u64, u32) },
}

#[derive(Default)]
pub(super) struct ScanState {
    source: Option<Source>,
    job: Option<Control>,
    /// Counts the scans started; results of an older one are dropped.
    id: u64,
    progress: Option<ScanProgress>,
    /// The running patch of the tab's folder's level.
    patch: Option<Control>,
}

impl ScanState {
    /// Whether the tree (being) made fits the list's state.
    pub fn fits(&self, local: bool, generation: (u64, u64, u32), refreshes: u64) -> bool {
        self.source == Some(if local { Source::Disk { refreshes } } else { Source::List { generation } })
    }

    pub fn running(&self) -> bool {
        self.job.is_some()
    }

    /// The running scan's totals so far.
    pub fn progress(&self) -> Option<ScanProgress> {
        self.job.as_ref().map(|_| self.progress.unwrap_or_default())
    }

    /// Stops a running scan and patch, dropping their results on the way; a stopped scan starts again when the view
    /// comes back. Returns whether a patch was stopped.
    fn stop(&mut self) -> bool {
        let (job, patch) = (self.job.take(), self.patch.take());
        if job.is_none() && patch.is_none() {
            return false;
        }
        (self.id, self.progress) = (self.id + 1, None);
        if let Some(job) = job {
            job.cancel();
            self.source = None;
        }
        patch.inspect(Control::cancel).is_some()
    }
}

/// A closed tab stops its walk of the disk.
impl Drop for ScanState {
    fn drop(&mut self) {
        self.stop();
    }
}

impl FileList {
    /// Starts reading the tree below the root.
    pub(super) fn space_scan(&mut self, local: bool) {
        let (loading, stamp) = (self.is_loading(), self.built_stamp());
        let sc = &mut self.space.scan;
        for old in [sc.job.take(), sc.patch.take()].into_iter().flatten() {
            old.cancel();
        }
        sc.id += 1;
        sc.progress = None;
        let Some(root) = self.space.root.clone() else { return };
        if !local {
            if loading {
                sc.source = None;
                return;
            }
            sc.source = Some(Source::List { generation: stamp });
            let mut order = self.view.clone();
            order.sort_by_key(|&i| std::cmp::Reverse(self.listing.item(i as usize).size));
            let items = order.iter().map(|&i| {
                let it = self.listing.item(i as usize);
                (self.listing.os_name(i as usize).to_owned(), it.size, it.is_dir())
            });
            let tree = filemar_core::space::flat(root, items);
            return self.space_swap_tree(Arc::new(tree), order);
        }
        sc.source = Some(Source::Disk { refreshes: self.space.refreshes });
        let control = Control::new();
        sc.job = Some(control.clone());
        let (id, send, reader) = (sc.id, self.sender(), self.platform.dir_reader());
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
        let tree = self.space.tree.clone();
        let Some((tree, folder)) = tree.and_then(|t| filemar_core::space::node_of(&t, &self.folder).map(|f| (t, f)))
        else {
            return self.space_scan(true);
        };
        let sc = &mut self.space.scan;
        if let Some(old) = sc.patch.take() {
            old.cancel();
        }
        sc.id += 1;
        let control = Control::new();
        sc.patch = Some(control.clone());
        let (id, send, listing, reader) = (sc.id, self.sender(), self.listing.clone(), self.platform.dir_reader());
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
        if self.space.scan.stop() {
            self.space.stale = true;
        }
    }

    /// A message of scan `id` arrived; one of an older scan is dropped.
    pub(in crate::list) fn set_space(&mut self, id: u64, msg: SpaceMsg) {
        if id != self.space.scan.id {
            return;
        }
        match msg {
            SpaceMsg::Progress(p) => self.space.scan.progress = Some(p),
            SpaceMsg::Done(tree) => {
                (self.space.scan.job, self.space.scan.patch) = (None, None);
                self.space.scan.progress = None;
                self.space_swap_tree(tree, Vec::new());
            }
        }
    }

    /// Shows `tree` (`flat`: the list item of each node below the root of a flat tree, else empty): the picked
    /// nodes, the keyboard focus and the folder of the sunburst's side list are found again in it by their paths (a
    /// new scan of the same root), the focus is the tab's folder, shown whole.
    fn space_swap_tree(&mut self, tree: Arc<UsageTree>, flat: Vec<u32>) {
        let old = self.space.tree.take();
        let path =
            |n: u32| old.as_deref().filter(|t| n != super::NONE && (n as usize) < t.nodes.len()).map(|t| t.path(n));
        let picked: Vec<_> = self.space.picked.iter().filter_map(|&n| path(n)).collect();
        let cursor = self.space.cursor.and_then(path);
        let listed = path(self.space.listed);
        let sp = &mut self.space;
        let find = |p: &std::path::Path| filemar_core::space::node_of(&tree, p);
        sp.picked = picked.iter().filter_map(|p| find(p)).collect();
        sp.cursor = cursor.as_deref().and_then(find);
        sp.spans = filemar_core::space::Spans::new(&tree);
        sp.focus = filemar_core::space::node_of(&tree, &self.folder).unwrap_or(0);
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

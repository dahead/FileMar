//! The space views' scan on a worker (`filemar_fs::usage::scan_usage`): every folder below the root, complete sizes,
//! the largest files per folder and the rest summed up; other file systems are counted as a folder and not entered.
//! Running totals arrive about five times a second for the status bar. Started when the root changes or the list is
//! refreshed, cancelled when another starts. A change the watcher saw in the tab's folder patches that level of the
//! tree on a worker from the list's items instead (`model::patch`); deeper changes wait for a refresh. A folder that is
//! not scanned (a server folder, search results, a virtual folder) gets a flat tree of the list's items once it is
//! read, a node for each of them.

use super::Space;
use crate::model::{Chart, FlatItem};
use crate::pick::{Flat, FlatItems};
use filemar_fs::listing::{Attr, Attrs};
use filemar_fs::path::Place;
use filemar_fs::usage::{self, ScanProgress, UsageId, UsageTree};
use filemar_view::scan_job::{Feed, OfRun, Source};
use filemar_view::view_cx::ViewMut;
use std::path::Path;
use std::sync::Arc;

/// What a scan sends back.
pub(crate) enum SpaceMsg {
    Progress(ScanProgress),
    Done(Arc<UsageTree>),
}

impl Space {
    /// Starts reading the tree below the root.
    pub(super) fn scan(&mut self, vcx: &mut ViewMut<'_>, feed: Feed) {
        let (loading, stamp) = (vcx.is_loading(), vcx.built_stamp());
        self.slot.job_mut().restart();
        if feed == Feed::Disk || loading {
            self.forget_flat();
        }
        let Some(root) = self.slot.root().map(Path::to_path_buf) else { return };
        let refreshes = vcx.core.content().refresh_generation();
        let sc = self.slot.job_mut();
        if feed == Feed::List {
            if loading {
                sc.set_source(None);
                return;
            }
            sc.set_source(Some(Source::List { generation: stamp }));
            let mut order = vcx.core.shown().view().to_vec();
            order.sort_by_key(|&i| std::cmp::Reverse(vcx.core.listing().item(i).size));
            let items = order.iter().map(|&i| {
                let it = vcx.core.listing().item(i);
                (i, FlatItem { name: vcx.core.listing().os_name(i).to_owned(), size: it.size, kind: it.kind() })
            });
            let (tree, nodes) = crate::model::flat(root, items);
            let flat = Flat { taken: stamp.index, items: FlatItems::new(tree.nodes.len(), nodes) };
            return self.swap_tree(vcx, Arc::new(tree), Some(flat));
        }
        let Some(root) = vcx.place_at(&root).and_then(Place::into_local_folder) else { return };
        sc.set_source(Some(Source::Disk { refreshes }));
        let (id, control) = sc.start();
        let (send, reader) = (vcx.core.view_sender(super::ID), vcx.host().dir_reader());
        let started = filemar_ui_base::worker::spawn("space-scan", move || {
            let mut progress = |p| send.send(OfRun { run: id, msg: SpaceMsg::Progress(p) });
            if let Ok(tree) = usage::scan_usage(&root, reader.as_ref(), &control, &mut progress) {
                send.send(OfRun { run: id, msg: SpaceMsg::Done(Arc::new(tree)) });
            }
        });
        if !started {
            self.slot.job_mut().finish();
        }
    }

    /// Brings the tab's folder's level of the tree up to date with the list's items on a worker (the watcher saw a
    /// change there), scanning only subfolders that are new; without a tree or that folder in it, scans again.
    pub(super) fn patch(&mut self, vcx: &mut ViewMut<'_>) {
        let tree = self.slot.get().map(|chart| chart.tree().clone());
        let Some((tree, folder)) = tree.and_then(|t| crate::model::node_of(&t, vcx.core.folder()).map(|f| (t, f)))
        else {
            return self.scan(vcx, Feed::Disk);
        };
        let local = |path: &std::path::Path| vcx.place_at(path).and_then(Place::into_local_folder);
        let (Some(dir), Some(root)) = (local(&tree.path(folder)), local(&tree.root)) else {
            return self.scan(vcx, Feed::Disk);
        };
        let (id, control) = self.slot.job_mut().start_patch();
        let (send, listing, reader) =
            (vcx.core.view_sender(super::ID), vcx.core.content().shared(), vcx.host().dir_reader());
        let started = filemar_ui_base::worker::spawn("space-patch", move || {
            let mut tree = UsageTree::clone(&tree);
            let volumes = reader.volumes(&root);
            // Each name once: an entry the folder lists again stands for a file counted already.
            let once = listing.ixs().filter(|&i| !listing[i].is_removed() && !listing[i].repeats_name());
            let items = once.map(|i| (listing.os_name(i), listing.meta(i)));
            let mut scan_new = |name: &std::ffi::OsStr, attrs: Attrs| {
                let path = dir.join(name);
                let enters = (!attrs.has(Attr::Reparse) && volumes.mount_points.is_empty())
                    || volumes.enters(reader.as_ref(), &path, attrs);
                enters.then(|| usage::scan_usage(&path, reader.as_ref(), &control, &mut |_| {}).ok()).flatten()
            };
            crate::model::patch_level(&mut tree, folder, items, &mut scan_new);
            if !control.is_cancelled() {
                send.send(OfRun { run: id, msg: SpaceMsg::Done(Arc::new(tree)) });
            }
        });
        if !started {
            self.slot.job_mut().finish_patch();
        }
    }

    /// The view went: its walk of the disk stops (a stopped patch is made again when it comes back).
    pub(crate) fn stop_walk(&mut self) {
        if self.slot.job_mut().stop() {
            self.slot.set_stale(true);
        }
    }

    /// A message of scan `id` arrived; one of an older scan is dropped.
    pub(super) fn take_msg(&mut self, vcx: &mut ViewMut<'_>, OfRun { run: id, msg }: OfRun<SpaceMsg>) {
        if id != self.slot.job().run() {
            return;
        }
        match msg {
            SpaceMsg::Progress(p) => self.slot.job_mut().set_progress(p),
            SpaceMsg::Done(tree) => {
                self.slot.job_mut().finish();
                self.swap_tree(vcx, tree, None);
            }
        }
    }

    /// Lets a flat tree go: its nodes stand for the items of a list that is gone or being read again, so a click,
    /// key or drop on them until the next tree would act on other items.
    fn forget_flat(&mut self) {
        if !self.nodes.is_flat() {
            return;
        }
        self.nodes.forget();
        self.slot.drop_model();
        self.picks.set_cursor(None);
        self.hover.clear();
        self.framing.reset();
        self.side.show(UsageId::ROOT);
        self.map.clear_hits();
    }

    /// Shows `tree` (`flat`: what a flat tree was made of, `None` for a scanned one): the picked nodes, the keyboard
    /// focus and the folder of the sunburst's side list are found again in it by their paths (a
    /// new scan of the same root), the focus is the tab's folder, shown whole.
    fn swap_tree(&mut self, vcx: &mut ViewMut<'_>, tree: Arc<UsageTree>, flat: Option<Flat>) {
        let old = self.slot.model().cloned();
        self.slot.drop_model();
        let path = |n: UsageId| old.as_deref().filter(|t| t.get(n).is_some()).map(|t| t.path(n));
        let picked: Vec<_> = self.nodes.picked().iter().filter_map(|&n| path(n)).collect();
        let cursor = self.picks.cursor().and_then(path);
        let listed = path(self.side.listed());
        let tree = Arc::new(Chart::new(tree));
        let find = |p: &std::path::Path| crate::model::node_of(&tree, p);
        self.nodes.set_picked(picked.iter().filter_map(|p| find(p)).collect());
        self.picks.set_cursor(cursor.as_deref().and_then(find));
        let focus = crate::model::node_of(&tree, vcx.core.folder()).unwrap_or(UsageId::ROOT);
        let below = |n: &UsageId| crate::model::is_below(&tree, *n, focus);
        self.side.set_listed(listed.as_deref().and_then(find).filter(below).unwrap_or(focus));
        self.framing.jump(focus, tree.spans());
        self.hover.clear();
        self.colors.forget();
        self.nodes.new_tree(flat);
        self.map.clear_hits();
        self.slot.put_model(tree);
    }
}

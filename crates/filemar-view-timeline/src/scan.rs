//! The timeline's folder scan on a worker (`filemar_fs::tree::scan`, one level deep): each shown subfolder's count of
//! entries, which makes its segment taller. Started once the shown folder is read (again after a refresh), cancelled
//! when the list moves on. Search results, server folders, archives and virtual folders are not scanned.

use super::Timeline;
use crate::theme as tm;
use filemar_fs::listing::ItemIx;
use filemar_fs::tree::{Limits, NodeKind, Tree, scan};
use filemar_view::scan_job::ScanJob;
use filemar_view::view_cx::{ViewMut, ViewRead};
use std::ffi::OsString;
use std::sync::Arc;

/// A folder scan of the timeline's worker (the run is the load generation).
pub(super) struct Scanned {
    /// The refresh it was for.
    pub(super) refresh: u64,
    pub(super) tree: Arc<Tree>,
    /// The folder items of the tree's top nodes, in its order.
    pub(super) names: Vec<std::ffi::OsString>,
}

/// A running or finished scan, for (load generation, refresh).
#[derive(Default)]
pub(crate) struct ScanState {
    job: ScanJob<(u64, u64)>,
}

impl Timeline {
    /// Starts the scan of the shown folder's subfolders when it is due.
    pub(super) fn scan(&mut self, vcx: &mut ViewMut<'_>) {
        let key = (vcx.core.content().load_generation(), vcx.core.content().refresh_generation());
        if self.weights.scan.job.fits(key) {
            return;
        }
        self.weights.scan.job.restart();
        // The counts of another load name other items: they go at once, not when the new folder is read. After a
        // refresh they stay (found by name) until the new ones come.
        let same_load = self.weights.scan.job.source().is_some_and(|k| k.0 == key.0);
        if !same_load && self.weights.folders.take().is_some() {
            self.weights.folder_nodes.clear();
            self.weights.scans += 1;
        }
        if vcx.is_loading() {
            return;
        }
        self.weights.scan.job.set_source(Some(key));
        if vcx.in_search() || !vcx.core.place().kind().items_local() {
            return;
        }
        let items: Vec<ItemIx> = vcx
            .core
            .shown()
            .view()
            .iter()
            .copied()
            .filter(|&i| vcx.core.listing().item(i).is_dir())
            .take(tm::SCAN_FOLDERS)
            .collect();
        if items.is_empty() {
            return;
        }
        let tops: Vec<OsString> = items.iter().map(|&i| vcx.core.listing().os_name(i).to_owned()).collect();
        let (_, control) = self.weights.scan.job.start();
        let limits = Limits {
            levels: 1,
            files_per_dir: 0,
            dirs_per_dir: 0,
            max_nodes: items.len() as u32 + 1,
            show_hidden: vcx.core.shown().show_hidden(),
            mounted_tops: true,
        };
        let (send, reader, root) = (
            vcx.core.view_sender(super::ID),
            filemar_platform::current().dir_reader(),
            vcx.core.folder().to_path_buf(),
        );
        let started = filemar_ui_base::worker::spawn("timeline-scan", move || {
            if let Ok(tree) = scan(&root, &tops, reader.as_ref(), limits, &control) {
                send.send(key.0, Scanned { refresh: key.1, tree: Arc::new(tree), names: tops });
            }
        });
        if !started {
            self.weights.scan.job.finish();
        }
    }

    /// A scan arrived from the worker; one for an older load or refresh is dropped. `names` are the folders' names in
    /// the order of the tree's top nodes.
    pub(super) fn set_folders(
        &mut self,
        vcx: &mut ViewMut<'_>,
        key: (u64, u64),
        tree: Arc<Tree>,
        names: Vec<OsString>,
    ) {
        if !self.weights.scan.job.fits(key) || key.0 != vcx.core.content().load_generation() {
            return;
        }
        self.weights.scan.job.finish();
        self.weights.folder_nodes = names.into_iter().enumerate().map(|(node, name)| (name, node as u32)).collect();
        self.weights.folders = Some(tree);
        self.weights.scans += 1;
    }

    /// The count of entries of folder `item`, once its scan read it.
    pub(super) fn folder_count(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<u32> {
        let node = *self.weights.folder_nodes.get(vcx.core.listing().os_name(item))?;
        let n = &self.weights.folders.as_deref()?.nodes()[node as usize];
        (n.kind == NodeKind::Folder { read: true }).then_some(n.entries)
    }
}

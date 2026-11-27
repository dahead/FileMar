//! The timeline's folder scan on a worker (core `scape::scan`, one level deep): each shown subfolder's count of
//! entries, which makes its segment taller. Started once the shown folder is read (again after a refresh),
//! cancelled when the list moves on. Search results, server folders, archives and virtual folders are not scanned.

use super::super::FileList;
use super::super::receive::Async;
use super::super::scan_job::ScanJob;
use crate::theme::timeline as tm;
use filemar_core::scape::scan::{Limits, NodeKind, Tree, scan};
use std::ffi::OsString;
use std::sync::Arc;

/// A running or finished scan, for (load generation, refresh).
#[derive(Default)]
pub(in crate::list) struct ScanState {
    job: ScanJob<(u64, u64)>,
    /// Counts the refreshes (F5 counts the subfolders again).
    refreshes: u64,
}

impl FileList {
    /// Starts the scan of the shown folder's subfolders when it is due.
    pub(super) fn timeline_scan(&mut self) {
        let key = (self.core.load_generation, self.views.timeline.scan.refreshes);
        if self.views.timeline.scan.job.fits(key) {
            return;
        }
        self.views.timeline.scan.job.restart();
        // The counts of another load name other items: they go at once, not when the new folder is read. After a
        // refresh they stay (found by name) until the new ones come.
        let same_load = self.views.timeline.scan.job.source().is_some_and(|k| k.0 == key.0);
        if !same_load && self.views.timeline.folders.take().is_some() {
            self.views.timeline.folder_nodes.clear();
            self.views.timeline.scans += 1;
        }
        if self.is_loading() {
            return;
        }
        self.views.timeline.scan.job.set_source(Some(key));
        if self.search.is_some() || !self.has_local_items() {
            return;
        }
        let items: Vec<u32> = self
            .core
            .view
            .iter()
            .copied()
            .filter(|&i| self.core.listing.item(i as usize).is_dir())
            .take(tm::SCAN_FOLDERS)
            .collect();
        if items.is_empty() {
            return;
        }
        let tops: Vec<OsString> = items.iter().map(|&i| self.core.listing.os_name(i as usize).to_owned()).collect();
        let (_, control) = self.views.timeline.scan.job.start();
        let limits = Limits {
            levels: 1,
            files_per_dir: 0,
            dirs_per_dir: 0,
            max_nodes: items.len() as u32 + 1,
            show_hidden: self.core.show_hidden,
            mounted_tops: true,
        };
        let (send, reader, root) = (self.sender(), self.core.platform.dir_reader(), self.core.folder.clone());
        let _ = std::thread::Builder::new().name("timeline-scan".into()).spawn(move || {
            if let Ok(tree) = scan(&root, &tops, reader.as_ref(), limits, &control) {
                send(Async::Timeline(key, Arc::new(tree), tops));
            }
        });
    }

    /// The list was refreshed: the subfolders are counted again once it is read.
    pub(in crate::list) fn timeline_refreshed(&mut self) {
        // A state not made yet has no scan to tell apart from a refreshed one.
        if let Some(tl) = self.views.timeline.made_mut() {
            tl.scan.refreshes += 1;
        }
    }

    /// A scan arrived from the worker; one for an older load or refresh is dropped. `names` are the folders' names in
    /// the order of the tree's top nodes.
    pub(in crate::list) fn set_timeline_folders(&mut self, key: (u64, u64), tree: Arc<Tree>, names: Vec<OsString>) {
        if !self.views.timeline.scan.job.fits(key) || key.0 != self.core.load_generation {
            return;
        }
        self.views.timeline.scan.job.finish();
        self.views.timeline.folder_nodes =
            names.into_iter().enumerate().map(|(node, name)| (name, node as u32)).collect();
        self.views.timeline.folders = Some(tree);
        self.views.timeline.scans += 1;
    }

    /// The count of entries of folder `item`, once its scan read it.
    pub(super) fn timeline_folder_count(&self, item: u32) -> Option<u32> {
        let node = *self.views.timeline.folder_nodes.get(self.core.listing.os_name(item as usize))?;
        let n = &self.views.timeline.folders.as_deref()?.nodes[node as usize];
        (n.kind == NodeKind::Folder { read: true }).then_some(n.entries)
    }
}

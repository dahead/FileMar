//! The timeline's folder scan on a worker (core `scape::scan`, one level deep): each shown subfolder's count of
//! entries, which makes its segment taller. Started once the shown folder is read (again after a refresh),
//! cancelled when the list moves on. Search results, server folders, archives and virtual folders are not scanned.

use super::super::FileList;
use super::super::receive::Async;
use crate::theme::timeline as tm;
use filemar_core::control::Control;
use filemar_core::scape::scan::{Limits, NodeKind, Tree, scan};
use std::ffi::OsString;
use std::sync::Arc;

/// A running or finished scan: the load generation it is for.
#[derive(Default)]
pub(in crate::list) struct ScanState {
    generation: Option<u64>,
    job: Option<Control>,
}

impl FileList {
    /// Starts the scan of the shown folder's subfolders when it is due.
    pub(super) fn timeline_scan(&mut self) {
        let generation = self.load_generation;
        if self.timeline.scan.generation == Some(generation) {
            return;
        }
        // The counts of another load name other items: they go at once, not when the new folder is read.
        if let Some(old) = self.timeline.scan.job.take() {
            old.cancel();
        }
        if self.timeline.folders.take().is_some() {
            self.timeline.folder_nodes.clear();
            self.timeline.scans += 1;
        }
        if self.is_loading() {
            return;
        }
        self.timeline.scan.generation = Some(generation);
        if self.search.is_some() || !self.has_local_items() {
            return;
        }
        let items: Vec<u32> = self
            .view
            .iter()
            .copied()
            .filter(|&i| self.listing.item(i as usize).is_dir())
            .take(tm::SCAN_FOLDERS)
            .collect();
        if items.is_empty() {
            return;
        }
        let tops: Vec<OsString> = items.iter().map(|&i| self.listing.os_name(i as usize).to_owned()).collect();
        let control = Control::new();
        self.timeline.scan.job = Some(control.clone());
        let limits = Limits {
            levels: 1,
            files_per_dir: 0,
            dirs_per_dir: 0,
            max_nodes: items.len() as u32 + 1,
            show_hidden: self.show_hidden,
            mounted_tops: true,
        };
        let (send, reader, root) = (self.sender(), self.platform.dir_reader(), self.folder.clone());
        let _ = std::thread::Builder::new().name("timeline-scan".into()).spawn(move || {
            if let Ok(tree) = scan(&root, &tops, reader.as_ref(), limits, &control) {
                send(Async::Timeline(generation, Arc::new(tree), tops));
            }
        });
    }

    /// A scan arrived from the worker; one for an older load is dropped. `names` are the folders' names in the
    /// order of the tree's top nodes.
    pub(in crate::list) fn set_timeline_folders(&mut self, generation: u64, tree: Arc<Tree>, names: Vec<OsString>) {
        if generation != self.load_generation {
            return;
        }
        self.timeline.scan.job = None;
        self.timeline.folder_nodes = names.into_iter().enumerate().map(|(node, name)| (name, node as u32)).collect();
        self.timeline.folders = Some(tree);
        self.timeline.scans += 1;
    }

    /// The count of entries of folder `item`, once its scan read it.
    pub(super) fn timeline_folder_count(&self, item: u32) -> Option<u32> {
        let node = *self.timeline.folder_nodes.get(self.listing.os_name(item as usize))?;
        let n = &self.timeline.folders.as_deref()?.nodes[node as usize];
        (n.kind == NodeKind::Folder { read: true }).then_some(n.entries)
    }
}

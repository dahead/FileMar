//! The timeline's folder scan on a worker (core `scape::scan`, one level deep): each shown subfolder's count of
//! entries and its newest files, from which a folder card picks the pictures of its mosaic. Started once the shown
//! folder is read (again after a refresh), cancelled when the list moves on. Search results, server folders,
//! archives and virtual folders are not scanned.

use super::super::FileList;
use super::super::receive::Async;
use crate::theme::timeline as tm;
use filemar_core::control::Control;
use filemar_core::scape::scan::{Limits, Tree, scan};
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
        if self.is_loading() || self.timeline.scan.generation == Some(generation) {
            return;
        }
        if let Some(old) = self.timeline.scan.job.take() {
            old.cancel();
        }
        self.timeline.scan.generation = Some(generation);
        self.timeline.folders = None;
        self.timeline.folder_nodes.clear();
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
        let tops: Vec<std::ffi::OsString> =
            items.iter().map(|&i| self.listing.os_name(i as usize).to_owned()).collect();
        let control = Control::new();
        self.timeline.scan.job = Some(control.clone());
        let limits = Limits {
            levels: 1,
            files_per_dir: tm::SCAN_FILES,
            dirs_per_dir: 0,
            max_nodes: (items.len() as u32 + 1) * (tm::SCAN_FILES + 1),
            show_hidden: self.show_hidden,
            newest: true,
        };
        let (send, reader, root) = (self.sender(), self.platform.dir_reader(), self.folder.clone());
        let _ = std::thread::Builder::new().name("timeline-scan".into()).spawn(move || {
            if let Ok(tree) = scan(&root, &tops, reader.as_ref(), limits, &control) {
                send(Async::Timeline(generation, Arc::new(tree), items));
            }
        });
    }

    /// A scan arrived from the worker; one for an older load is dropped. `items` are the folder items in the order
    /// of the tree's top nodes.
    pub(in crate::list) fn set_timeline_folders(&mut self, generation: u64, tree: Arc<Tree>, items: Vec<u32>) {
        if generation != self.load_generation {
            return;
        }
        self.timeline.scan.job = None;
        self.timeline.folder_nodes = items.into_iter().enumerate().map(|(node, item)| (item, node as u32)).collect();
        self.timeline.folders = Some(tree);
    }

    /// The scanned contents of folder `item` and its node in them.
    pub(super) fn timeline_folder(&self, item: u32) -> Option<(&Tree, u32)> {
        let node = *self.timeline.folder_nodes.get(&item)?;
        Some((self.timeline.folders.as_deref()?, node))
    }

    /// The count of entries of folder `item`, once its scan read it.
    pub(super) fn timeline_folder_count(&self, item: u32) -> Option<u32> {
        let (tree, node) = self.timeline_folder(item)?;
        let n = &tree.nodes[node as usize];
        (n.kind == filemar_core::scape::scan::NodeKind::Folder { read: true }).then_some(n.entries)
    }
}

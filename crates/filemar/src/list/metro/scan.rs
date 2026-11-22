//! The metro map's folder scan on a worker (core `scape::scan`): the anchor's subfolders a few levels deep, breadth
//! first, links and other file systems not entered, no files kept. Started when the anchor changes or hidden items
//! are shown or hidden, cancelled when another starts. A folder that is not scanned (server folder, search
//! results, virtual folder) gets a tree of its subfolders from the list once it is read.

use super::super::FileList;
use super::super::receive::Async;
use crate::theme::metro as tm;
use filemar_core::control::Control;
use filemar_core::scape::scan::{Limits, Tree, scan};
use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::Arc;

/// What the tree is for: read from disk with or without hidden items, or taken from the list of a load.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Disk { hidden: bool },
    List { generation: u64 },
}

#[derive(Default)]
pub(in crate::list) struct ScanState {
    source: Option<Source>,
    job: Option<Control>,
}

impl ScanState {
    /// Whether the tree (being) made fits the list's state.
    pub(super) fn fits(&self, local: bool, hidden: bool, generation: u64) -> bool {
        self.source == Some(if local { Source::Disk { hidden } } else { Source::List { generation } })
    }

    /// Whether the tree was read from disk (its folders have entries, sizes and dates).
    pub(super) fn read_from_disk(&self) -> bool {
        matches!(self.source, Some(Source::Disk { .. }))
    }
}

impl FileList {
    /// Starts reading the tree below the anchor.
    pub(super) fn metro_scan(&mut self, local: bool, hidden: bool) {
        if let Some(old) = self.metro.scan.job.take() {
            old.cancel();
        }
        let Some(anchor) = self.metro.anchor.clone() else { return };
        if !local {
            if self.is_loading() {
                self.metro.scan.source = None;
                return;
            }
            let name = anchor.file_name().unwrap_or(anchor.as_os_str());
            let dirs = self.view.iter().map(|&i| i as usize).filter(|&i| self.listing.item(i).is_dir());
            let names: Vec<&OsStr> = dirs.map(|i| self.listing.os_name(i)).collect();
            self.metro.scan.source = Some(Source::List { generation: self.load_generation });
            let tree = Arc::new(Tree::flat(name, names));
            return self.set_metro_tree(anchor.clone(), tree);
        }
        self.metro.scan.source = Some(Source::Disk { hidden });
        let control = Control::new();
        self.metro.scan.job = Some(control.clone());
        let limits = Limits {
            levels: tm::SCAN_LEVELS,
            files_per_dir: 0,
            dirs_per_dir: tm::SCAN_PER_FOLDER,
            max_nodes: tm::SCAN_FOLDERS,
            show_hidden: hidden,
            mounted_tops: true,
        };
        // The anchor is the one top node of a scan of its parent (a drive's root: of itself, by an empty name).
        let (root, top): (PathBuf, std::ffi::OsString) = match (anchor.parent(), anchor.file_name()) {
            (Some(parent), Some(name)) => (parent.to_path_buf(), name.to_owned()),
            _ => (anchor.clone(), Default::default()),
        };
        let (send, reader) = (self.sender(), self.platform.dir_reader());
        let _ = std::thread::Builder::new().name("metro-scan".into()).spawn(move || {
            if let Ok(tree) = scan(&root, &[top], reader.as_ref(), limits, &control) {
                send(Async::Metro(anchor, Arc::new(tree)));
            }
        });
    }

    /// A tree arrived; one for another anchor is dropped.
    pub(in crate::list) fn set_metro_tree(&mut self, anchor: PathBuf, tree: Arc<Tree>) {
        if self.metro.anchor.as_ref() != Some(&anchor) {
            return;
        }
        self.metro.scan.job = None;
        self.metro.tree = Some(tree);
        self.metro.trees += 1;
    }
}

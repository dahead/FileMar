//! The metro map's folder scan on a worker (core `scape::scan`): the anchor's subfolders a few levels deep, breadth
//! first, links and other file systems not entered, no files kept, with the tags the tag index knows below the anchor.
//! Started when the anchor changes, hidden items are shown or hidden or the list is refreshed, cancelled when another
//! starts. A folder that is not scanned (server folder, search results, virtual folder) gets a tree of its subfolders
//! from the list once it is read.

use super::super::FileList;
use super::super::receive::Async;
use super::super::scape::NodeTags;
use crate::theme::metro as tm;
use filemar_core::control::Control;
use filemar_core::scape::scan::{Limits, Tree, scan};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What the tree is for: read from disk with or without hidden items (and for which refresh), or taken from the
/// list of a load.
/// `List` holds `FileList::built_stamp`: a refresh that brings other items changes it, and so do a search's hits.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Disk { hidden: bool, refreshes: u64 },
    List { generation: (u64, u64, u32) },
}

/// The tags of `tree`'s folders below `anchor` as the tag index knows them (blocking: on the worker).
fn node_tags(tree: &Tree, anchor: &Path) -> NodeTags {
    let mut found: NodeTags = crate::tag_index::items_under(anchor.to_path_buf())
        .into_iter()
        .filter_map(|(path, value)| Some((FileList::metro_node_of(tree, anchor, &path)?, value.into_boxed_str())))
        .collect();
    found.sort_unstable_by_key(|(n, _)| *n);
    found
}

#[derive(Default)]
pub(in crate::list) struct ScanState {
    source: Option<Source>,
    job: Option<Control>,
}

impl ScanState {
    /// Whether the tree (being) made fits the list's state.
    pub(super) fn fits(&self, local: bool, hidden: bool, generation: (u64, u64, u32), refreshes: u64) -> bool {
        self.source == Some(if local { Source::Disk { hidden, refreshes } } else { Source::List { generation } })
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
            self.metro.scan.source = Some(Source::List { generation: self.built_stamp() });
            let tree = Arc::new(Tree::flat(name, names));
            return self.set_metro_tree(anchor.clone(), tree, Vec::new());
        }
        self.metro.scan.source = Some(Source::Disk { hidden, refreshes: self.metro.refreshes });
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
                let tags = node_tags(&tree, &anchor);
                send(Async::Metro(anchor, Arc::new(tree), tags));
            }
        });
    }

    /// A tree arrived with the tags of its folders; one for another anchor is dropped. It replaces the anchor's
    /// tree read before, if any, under the same map.
    pub(in crate::list) fn set_metro_tree(&mut self, anchor: PathBuf, tree: Arc<Tree>, tags: NodeTags) {
        if self.metro.anchor.as_ref() != Some(&anchor) {
            return;
        }
        self.metro.scan.job = None;
        self.metro_swap_tree(tree, Some(tags));
    }
}

//! The metro map's folder scan on a worker (core `scape::scan`): the anchor's subfolders a few levels deep, breadth
//! first, links and other file systems not entered, no files kept, with the tags the tag index knows below the anchor.
//! Started when the anchor changes, hidden items are shown or hidden or the list is refreshed, cancelled when another
//! starts. A folder that is not scanned (server folder, search results, virtual folder) gets a tree of its subfolders
//! from the list once it is read.

use super::super::core::BuiltStamp;
use super::super::receive::Async;
use super::super::scan_job::ScanJob;
use super::super::scape::NodeTags;
use super::Metro;
use crate::list::view_cx::ViewMut;
use crate::theme::metro as tm;
use filemar_scenes::scape::{Limits, Tree, scan};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What the tree is for: read from disk with or without hidden items (and for which refresh), or taken from the
/// list of a load.
/// `List` holds `FileList::built_stamp`: a refresh that brings other items changes it, and so do a search's hits.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::list) enum Source {
    Disk { hidden: bool, refreshes: u64 },
    List { generation: BuiltStamp },
}

/// The tags of `tree`'s folders below `anchor` as the tag index knows them (blocking: on the worker).
fn node_tags(tree: &Tree, anchor: &Path) -> NodeTags {
    let mut found: NodeTags = crate::tag_index::items_under(anchor.to_path_buf())
        .into_iter()
        .filter_map(|(path, value)| Some((Metro::node_of(tree, anchor, &path)?, value.into_boxed_str())))
        .collect();
    found.sort_unstable_by_key(|(n, _)| *n);
    found
}

pub(in crate::list) type ScanState = ScanJob<Source>;

impl ScanState {
    /// Whether the tree (being) made fits the list's state.
    pub(super) fn fits_list(&self, local: bool, hidden: bool, generation: BuiltStamp, refreshes: u64) -> bool {
        self.fits(if local { Source::Disk { hidden, refreshes } } else { Source::List { generation } })
    }

    /// Whether the tree was read from disk (its folders have entries, sizes and dates).
    pub(super) fn read_from_disk(&self) -> bool {
        matches!(self.source(), Some(Source::Disk { .. }))
    }
}

impl Metro {
    /// Starts reading the tree below the anchor.
    pub(super) fn scan(&mut self, vcx: &mut ViewMut<'_>, local: bool, hidden: bool) {
        self.slot.job_mut().restart();
        let Some(anchor) = self.slot.root().map(Path::to_path_buf) else { return };
        if !local {
            if vcx.is_loading() {
                self.slot.job_mut().set_source(None);
                return;
            }
            let name = anchor.file_name().unwrap_or(anchor.as_os_str());
            let dirs = vcx.core.shown().view().iter().copied().filter(|&i| vcx.core.listing()[i].is_dir());
            let names: Vec<&OsStr> = dirs.map(|i| vcx.core.listing().os_name(i)).collect();
            let generation = vcx.built_stamp();
            self.slot.job_mut().set_source(Some(Source::List { generation }));
            let tree = Arc::new(Tree::flat(name, names));
            return self.receive_tree(self.slot.job().run(), anchor.clone(), tree, Vec::new());
        }
        let refreshes = self.slot.refreshes();
        self.slot.job_mut().set_source(Some(Source::Disk { hidden, refreshes }));
        let (run, control) = self.slot.job_mut().start();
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
        let (send, reader) = (vcx.core.link().sender(), filemar_platform::current().dir_reader());
        let _ = crate::worker::start("metro-scan", move || {
            if let Ok(tree) = scan(&root, &[top], reader.as_ref(), limits, &control) {
                let tags = node_tags(&tree, &anchor);
                send(Async::Metro(run, anchor, Arc::new(tree), tags));
            }
        });
    }

    /// A tree of scan `run` arrived with the tags of its folders; one of an older scan or for another anchor is
    /// dropped. It replaces the anchor's tree read before, if any, under the same map.
    pub(in crate::list) fn receive_tree(&mut self, run: u64, anchor: PathBuf, tree: Arc<Tree>, tags: NodeTags) {
        if run != self.slot.job().run() || self.slot.root() != Some(anchor.as_path()) {
            return;
        }
        self.slot.job_mut().finish();
        self.swap_tree(tree, Some(tags));
    }
}

//! The metro map's folder scan on a worker (`filemar_fs::tree::scan`): the anchor's subfolders a few levels deep,
//! breadth first, links and other file systems not entered, no files kept, with the tags the tag index knows below the
//! anchor. Started when the anchor changes, hidden items are shown or hidden or the list is refreshed, cancelled when
//! another starts. A folder that is not scanned (server folder, search results, virtual folder) gets a tree of its
//! subfolders from the list once it is read.

use super::{Metro, Slot, node_of};
use crate::theme as tm;
use filemar_fs::listing::Hidden;
use filemar_fs::path::LocalPath;
use filemar_fs::path::Place;
use filemar_fs::tree::{Limits, Tree, scan};
use filemar_view::core::BuiltStamp;
use filemar_view::node_tags::NodeTags;
use filemar_view::scan_job::{Feed, RunId, ScanJob};
use filemar_view::view_cx::ViewMut;
use filemar_view::view_host::ViewHost;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A folder scan of the metro map's worker: its run, the top folder it is for, the tree, the tags of its folders.
pub(super) struct Scanned {
    /// The scan's run.
    pub(super) run: RunId,
    pub(super) anchor: PathBuf,
    pub(super) tree: Arc<Tree>,
    pub(super) tags: NodeTags,
}

/// What the tree is for: read from disk with or without hidden items (and for which refresh), or taken from the
/// list of a load.
/// `List` holds `FileList::built_stamp`: a refresh that brings other items changes it, and so do a search's hits.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    Disk { hidden: Hidden, refreshes: u64 },
    List { generation: BuiltStamp },
}

/// The tags of `tree`'s folders below `anchor` as the tag index knows them (blocking: on the worker).
fn node_tags(host: &dyn ViewHost, tree: &Tree, anchor: &LocalPath) -> NodeTags {
    let mut found: NodeTags = host
        .tags_under(anchor.clone())
        .into_iter()
        .filter_map(|(path, tags)| Some((node_of(tree, anchor, &path)?, tags)))
        .collect();
    found.sort_unstable_by_key(|(n, _)| *n);
    found
}

pub(crate) type ScanState = ScanJob<Source>;

/// Whether the tree (being) made by `job` fits the list's state.
pub(super) fn fits_list(job: &ScanState, feed: Feed, hidden: Hidden, generation: BuiltStamp, refreshes: u64) -> bool {
    job.fits(match feed {
        Feed::Disk => Source::Disk { hidden, refreshes },
        Feed::List => Source::List { generation },
    })
}

/// Whether the tree of `job` was read from disk (its folders have entries, sizes and dates).
pub(super) fn read_from_disk(job: &ScanState) -> bool {
    matches!(job.source(), Some(Source::Disk { .. }))
}

/// Starts reading the tree below the anchor of `slot`. A folder that is not scanned (fed by the list) gets its tree
/// from the list at once: returned as (run, anchor, tree) to be received; `None` otherwise.
pub(super) fn start(
    slot: &mut Slot,
    vcx: &mut ViewMut<'_>,
    feed: Feed,
    hidden: Hidden,
) -> Option<(RunId, PathBuf, Arc<Tree>)> {
    slot.job_mut().restart();
    let anchor = slot.root().map(Path::to_path_buf)?;
    if feed == Feed::List {
        if vcx.is_loading() {
            slot.job_mut().set_source(None);
            return None;
        }
        let name = anchor.file_name().unwrap_or(anchor.as_os_str());
        let dirs = vcx.core.shown().view().iter().copied().filter(|&i| vcx.core.listing()[i].is_dir());
        let names: Vec<&OsStr> = dirs.map(|i| vcx.core.listing().os_name(i)).collect();
        let generation = vcx.built_stamp();
        slot.job_mut().set_source(Some(Source::List { generation }));
        let tree = Arc::new(Tree::flat(name, names));
        return Some((slot.job().run(), anchor.clone(), tree));
    }
    let local = vcx.place_at(&anchor).and_then(Place::into_local_folder)?;
    let refreshes = vcx.core.content().refresh_generation();
    slot.job_mut().set_source(Some(Source::Disk { hidden, refreshes }));
    let (run, control) = slot.job_mut().start();
    let limits = Limits {
        levels: tm::SCAN_LEVELS,
        files_per_dir: 0,
        dirs_per_dir: tm::SCAN_PER_FOLDER,
        max_nodes: tm::SCAN_FOLDERS,
        show_hidden: hidden == Hidden::Show,
        mounted_tops: true,
    };
    // The anchor is the one top node of a scan of its parent (a drive's root: of itself, by an empty name).
    let (root, top): (LocalPath, std::ffi::OsString) = match (local.folder(), local.file_name()) {
        (Some(parent), Some(name)) => (parent, name.to_owned()),
        _ => (local.clone(), Default::default()),
    };
    let (send, reader, host) = (vcx.core.view_sender(super::ID), filemar_platform::current().dir_reader(), vcx.host());
    let started = filemar_ui_base::worker::spawn("metro-scan", move || {
        if let Ok(tree) = scan(&root, &[top], reader.as_ref(), limits, &control) {
            let tags = node_tags(host, &tree, &local);
            send.send(Scanned { run, anchor, tree: Arc::new(tree), tags });
        }
    });
    if !started {
        slot.job_mut().finish();
    }
    None
}

impl Metro {
    /// A tree of scan `run` arrived with the tags of its folders; one of an older scan or for another anchor is
    /// dropped. It replaces the anchor's tree read before, if any, under the same map.
    pub(super) fn receive_tree(&mut self, run: RunId, anchor: PathBuf, tree: Arc<Tree>, tags: NodeTags) {
        if run != self.slot.job().run() || self.slot.root() != Some(anchor.as_path()) {
            return;
        }
        self.slot.job_mut().finish();
        self.swap_tree(tree, Some(tags));
    }
}

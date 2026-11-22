//! The landscape's subfolder scan on a worker (core `scape::scan`): started once the shown folder is read
//! (again after a refresh, and after an operation changed a folder below it), cancelled when the list moves on;
//! the result replaces the scene's subfolder contents. The same worker first reads the parent folder for the
//! hinterland (core `scape::behind`). The FSN view scans the whole tree up to its budget (core `scape::fsn::LIMITS`)
//! and has no hinterland; it does not enter linked subfolders and takes the tags the tag index knows below the
//! folder along. Search results, archives and virtual folders are not scanned.

use super::super::FileList;
use super::super::receive::Async;
use filemar_core::control::Control;
use filemar_core::scape::behind::{self, Hinterland};
use filemar_core::scape::fsn;
use filemar_core::scape::scan::{Limits, Tree, scan};
use filemar_core::scape::scene::MAX_ROOT_DIRS;
use std::path::Path;
use std::sync::Arc;

/// Stored tag values of scan nodes (node, value).
pub(in crate::list) type NodeTags = Vec<(u32, Box<str>)>;

/// The tags of `tree`'s nodes below `root` as the tag index knows them (blocking: on the worker).
fn node_tags(tree: &Tree, root: &Path) -> NodeTags {
    let mut found: NodeTags = crate::tag_index::items_under(root.to_path_buf())
        .into_iter()
        .filter_map(|(path, value)| Some((tree.find(root, &path)?, value.into_boxed_str())))
        .collect();
    found.sort_unstable_by_key(|(n, _)| *n);
    found
}

/// A running or finished scan: the load generation it is for and whether for the FSN view.
#[derive(Default)]
pub(in crate::list) struct ScanState {
    generation: Option<(u64, bool)>,
    job: Option<Control>,
    /// The next scan is only for the subfolders (after an operation): the parent folder stays as read.
    keep_behind: bool,
}

impl FileList {
    /// Starts the scan of the shown folder's subfolders when it is due.
    pub(super) fn scape_scan(&mut self) {
        let (generation, fsn) = (self.load_generation, self.is_fsn());
        if self.is_loading() || self.scape.scan.generation == Some((generation, fsn)) {
            return;
        }
        if let Some(old) = self.scape.scan.job.take() {
            old.cancel();
        }
        self.scape.scan.generation = Some((generation, fsn));
        if self.search.is_some() || !self.has_local_items() {
            return;
        }
        // The FSN view enters no links (their pedestals stay empty).
        let entered = |it: &filemar_core::listing::FileItem| it.is_dir() && !(fsn && it.is_link());
        let tops: Vec<std::ffi::OsString> = self
            .view
            .iter()
            .filter(|&&i| entered(self.listing.item(i as usize)))
            .take(MAX_ROOT_DIRS)
            .map(|&i| self.listing.os_name(i as usize).to_owned())
            .collect();
        // A rescan after an operation keeps the hinterland.
        let parent = !std::mem::take(&mut self.scape.scan.keep_behind) && self.folder.parent().is_some() && !fsn;
        if tops.is_empty() && !parent {
            return;
        }
        let control = Control::new();
        self.scape.scan.job = Some(control.clone());
        let limits = Limits { show_hidden: self.show_hidden, ..if fsn { fsn::LIMITS } else { Limits::default() } };
        let (send, reader, root) = (self.sender(), self.platform.dir_reader(), self.folder.clone());
        let _ = std::thread::Builder::new().name("scape-scan".into()).spawn(move || {
            if parent && let Ok(Some(h)) = behind::read(&root, reader.as_ref(), limits.show_hidden, &control) {
                send(Async::ScapeBehind(generation, Arc::new(h)));
            }
            if !tops.is_empty()
                && let Ok(tree) = scan(&root, &tops, reader.as_ref(), limits, &control)
            {
                let tags = if fsn { node_tags(&tree, &root) } else { Vec::new() };
                send(Async::Scape(generation, Arc::new(tree), tags));
            }
        });
    }

    /// The parent folder arrived from the worker; one for an older load is dropped.
    pub(in crate::list) fn set_scape_behind(&mut self, generation: u64, behind: Arc<Hinterland>) {
        if generation != self.load_generation {
            return;
        }
        self.scape.behind = Some(behind);
        self.scape.tree_version += 1;
    }

    /// A scan arrived from the worker with the tags of its nodes; one for an older load is dropped.
    pub(in crate::list) fn set_scape_tree(&mut self, generation: u64, tree: Arc<Tree>, tags: NodeTags) {
        if generation != self.load_generation {
            return;
        }
        self.scape_set_node_tags(tags);
        self.scape.scan.job = None;
        self.scape_live_tree(&tree);
        self.scape.tree = Some(tree);
        self.scape.tree_version += 1;
        self.scape.picked.clear();
        // The filter keeps the subfolders with matches below them, which only the scan knows.
        if self.is_filtered() {
            self.rebuild_view();
        }
    }

    /// Scans the subfolders again at the next frame (an operation changed a folder below the shown one).
    pub(super) fn scape_rescan(&mut self) {
        self.scape.scan.generation = None;
        self.scape.scan.keep_behind = true;
    }

    /// The list shows another folder: the old scan stops and its contents go.
    pub(super) fn scape_forget_scan(&mut self) {
        if let Some(job) = self.scape.scan.job.take() {
            job.cancel();
        }
        (self.scape.scan.generation, self.scape.scan.keep_behind) = (None, false);
        if self.scape.tree.take().is_some() | self.scape.behind.take().is_some() {
            self.scape.tree_version += 1;
        }
        self.scape.picked.clear();
    }
}

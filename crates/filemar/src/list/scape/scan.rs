//! The landscape's subfolder scan on a worker (core `scape::scan`): started once the shown folder is read
//! (again after a refresh, and after an operation changed a folder below it), cancelled when the list moves on;
//! the result replaces the scene's subfolder contents. The same worker first reads the parent folder for the
//! hinterland (core `scape::behind`). The FSN view scans the whole tree up to its budget (core `scape::fsn::LIMITS`)
//! and has no hinterland; it does not enter linked subfolders and takes the tags the tag index knows below the
//! folder along. Its scans are saved (core `scape::saved`): a folder entered without a tree shown first gets its
//! last saved scan, at once, then the new scan replaces it, what came growing and what left sinking, and is saved.
//! Search results, archives and virtual folders are not scanned.

use super::super::FileList;
use super::super::receive::Async;
use filemar_core::control::Control;
use filemar_core::scape::behind::{self, Hinterland};
use filemar_core::scape::fsn;
use filemar_core::scape::saved::{self, Changes};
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

/// A scan from the worker.
pub(in crate::list) struct ScanArrival {
    tree: Arc<Tree>,
    /// The FSN view's tags of the tree's nodes.
    tags: NodeTags,
    /// The FSN view's saved scan, shown until the new one arrives.
    saved: bool,
    /// What the new scan changed against the saved one sent before it.
    changes: Option<Changes>,
}

/// A running or finished scan: the load generation it is for and whether for the FSN view.
#[derive(Default)]
pub(in crate::list) struct ScanState {
    generation: Option<(u64, bool)>,
    job: Option<Control>,
    /// The next scan is only for the subfolders (after an operation): the parent folder stays as read.
    keep_behind: bool,
    /// The tree shown is the FSN view's saved scan.
    saved_shown: bool,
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
        // A rescan replaces a tree already shown: the saved one would only flash up.
        let use_saved = fsn && self.scape.tree.is_none();
        let (send, reader, root) = (self.sender(), self.platform.dir_reader(), self.folder.clone());
        let _ = std::thread::Builder::new().name("scape-scan".into()).spawn(move || {
            if parent && let Ok(Some(h)) = behind::read(&root, reader.as_ref(), limits.show_hidden, &control) {
                send(Async::ScapeBehind(generation, Arc::new(h)));
            }
            if tops.is_empty() {
                return;
            }
            let tags = |tree: &Tree| if fsn { node_tags(tree, &root) } else { Vec::new() };
            let shown = use_saved.then(|| saved::load(&saved::dir(), &root, &limits)).flatten().map(Arc::new);
            if let Some(tree) = &shown {
                let arrival = ScanArrival { tree: tree.clone(), tags: tags(tree), saved: true, changes: None };
                send(Async::Scape(generation, Box::new(arrival)));
            }
            let Ok(tree) = scan(&root, &tops, reader.as_ref(), limits, &control) else { return };
            let changes = shown.as_deref().map(|old| saved::changes(old, &tree));
            let tree = Arc::new(tree);
            send(Async::Scape(
                generation,
                Box::new(ScanArrival { tree: tree.clone(), tags: tags(&tree), saved: false, changes }),
            ));
            if fsn && let Err(e) = saved::save(&saved::dir(), &root, &limits, &tree) {
                eprintln!("saving the FSN scan of {} failed: {e}", root.display());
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

    /// A scan arrived from the worker with the tags of its nodes; one for an older load is dropped, a saved one
    /// only shows while no tree is shown.
    pub(in crate::list) fn set_scape_tree(&mut self, generation: u64, arrival: ScanArrival) {
        let ScanArrival { tree, tags, saved, changes } = arrival;
        if generation != self.load_generation || (saved && self.scape.tree.is_some()) {
            return;
        }
        self.scape_set_node_tags(tags);
        if !saved {
            self.scape.scan.job = None;
        }
        match changes {
            Some(changes) if self.scape.scan.saved_shown => self.scape_live_refresh(&changes),
            _ if !saved => self.scape_live_tree(&tree),
            _ => {}
        }
        self.scape_keep_picked(&tree);
        self.scape.scan.saved_shown = saved;
        self.scape.tree = Some(tree);
        self.scape.tree_version += 1;
        // The filter keeps the subfolders with matches below them, which only the scan knows.
        if self.is_filtered() {
            self.rebuild_view();
        }
    }

    /// The picked nodes of the shown tree as nodes of `new` (by their paths): those gone are no longer picked.
    fn scape_keep_picked(&mut self, new: &Tree) {
        let Some(old) = self.scape.tree.as_deref() else { return self.scape.picked.clear() };
        let root = &self.folder;
        let picked = std::mem::take(&mut self.scape.picked);
        self.scape.picked = picked.into_iter().filter_map(|n| new.find(root, &old.path(root, n))).collect();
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
        let scan = &mut self.scape.scan;
        (scan.generation, scan.keep_behind, scan.saved_shown) = (None, false, false);
        if self.scape.tree.take().is_some() | self.scape.behind.take().is_some() {
            self.scape.tree_version += 1;
        }
        self.scape.picked.clear();
    }
}

//! The landscape's subfolder scan on a worker (`filemar_fs::tree::scan`): started once the shown folder is read (again
//! after a refresh, and after an operation changed a folder below it), cancelled when the list moves on; the result
//! replaces the scene's subfolder contents. The same worker first reads the parent folder for the hinterland
//! (`model::behind`). The FSN view scans the whole tree up to its budget (`model::fsn::LIMITS`) and has no hinterland;
//! it does not enter linked subfolders and takes the tags the tag index knows below the folder along. Search results,
//! archives and virtual folders are not scanned. The scan is the [`Survey`]'s.

use super::beams::TreeKeep;
use super::{LANDSCAPE, Scape, Sight, Survey};
use crate::model::{self, Hinterland, MAX_ROOT_DIRS};
use filemar_fs::tree::{Limits, Tree, scan};
use filemar_view::node_tags::{NodeTags, node_tags};
use filemar_view::scan_job::{Feed, ScanJob};
use filemar_view::view_cx::{KeptFolders, ListRequest, ViewMut};
use std::rc::Rc;
use std::sync::Arc;

/// What the landscape's worker sends back, and the list's load generation it scanned for.
pub(super) struct Scanned {
    pub(super) load: u64,
    pub(super) msg: ScapeMsg,
}

/// The landscape's worker messages.
pub(super) enum ScapeMsg {
    /// The subfolder scan, with the FSN view's tags of its nodes.
    Tree(Arc<Tree>, NodeTags),
    /// The parent folder.
    Behind(Arc<Hinterland>),
}

/// What a scan is for: a load generation, for the FSN view or the landscape.
#[derive(Clone, Copy, PartialEq, Eq)]
struct ScanFor {
    load: u64,
    fsn: bool,
}

/// A running or finished scan.
#[derive(Default)]
pub(crate) struct ScanState {
    job: ScanJob<ScanFor>,
    /// The next scan is only for the subfolders (after an operation): the parent folder stays as read.
    keep_behind: bool,
}

impl Survey {
    /// Starts the scan of the shown folder's subfolders when it is due.
    pub(super) fn scan(&mut self, vcx: &mut ViewMut<'_>) {
        let (generation, fsn) = (vcx.core.content().load_generation(), vcx.core.mode() == crate::FSN);
        if vcx.is_loading() || self.scan.job.fits(ScanFor { load: generation, fsn }) {
            return;
        }
        self.scan.job.restart();
        self.scan.job.set_source(Some(ScanFor { load: generation, fsn }));
        if vcx.feed() == Feed::List {
            return;
        }
        // The FSN view enters no links (their pedestals stay empty).
        let entered = |it: &filemar_fs::listing::FileItem| it.is_dir() && !(fsn && it.is_link());
        let tops: Vec<std::ffi::OsString> = vcx
            .core
            .shown()
            .view()
            .iter()
            .filter(|&&i| entered(vcx.core.listing().item(i)))
            .take(MAX_ROOT_DIRS)
            .map(|&i| vcx.core.listing().os_name(i).to_owned())
            .collect();
        // A rescan after an operation keeps the hinterland.
        let parent = !std::mem::take(&mut self.scan.keep_behind) && vcx.core.folder().parent().is_some() && !fsn;
        if tops.is_empty() && !parent {
            return;
        }
        let Some(root) = vcx.core.local_folder().cloned() else { return };
        let (_, control) = self.scan.job.start();
        let limits = Limits {
            show_hidden: vcx.core.shown().show_hidden(),
            ..if fsn { model::LIMITS } else { Limits::default() }
        };
        let (send, reader, host) =
            (vcx.core.view_sender(super::ID), filemar_platform::current().dir_reader(), vcx.host());
        let started = filemar_ui_base::worker::spawn("scape-scan", move || {
            if parent && let Ok(Some(h)) = model::read_hinterland(&root, reader.as_ref(), limits.show_hidden, &control)
            {
                send.send(Scanned { load: generation, msg: ScapeMsg::Behind(Arc::new(h)) });
            }
            if !tops.is_empty()
                && let Ok(tree) = scan(&root, &tops, reader.as_ref(), limits, &control)
            {
                let tags = if fsn { node_tags(host, &tree, &root) } else { Vec::new() };
                send.send(Scanned { load: generation, msg: ScapeMsg::Tree(Arc::new(tree), tags) });
            }
        });
        if !started {
            self.scan.job.finish();
        }
    }

    /// The parent folder arrived from the worker; one for an older load is dropped.
    pub(super) fn set_behind(&mut self, vcx: &mut ViewMut<'_>, generation: u64, behind: Arc<Hinterland>) {
        if generation != vcx.core.content().load_generation() {
            return;
        }
        self.behind = Some(behind);
        self.tree_version += 1;
    }

    /// The scan `tree` replaces the old one.
    fn set_tree(&mut self, tree: Arc<Tree>) {
        self.scan.job.finish();
        self.tree = Some(tree);
        self.tree_version += 1;
    }

    /// Scans the subfolders again at the next frame (an operation changed a folder below the shown one).
    pub(super) fn rescan(&mut self) {
        self.scan.job.set_source(None);
        self.scan.keep_behind = true;
    }

    /// The list shows another folder: the old scan stops and its contents go.
    pub(super) fn forget_scan(&mut self) {
        self.scan.job.restart();
        self.scan.job.set_source(None);
        self.scan.keep_behind = false;
        if self.tree.take().is_some() | self.behind.take().is_some() {
            self.tree_version += 1;
        }
    }
}

impl Scape {
    /// A scan arrived from the worker with the tags of its nodes; one for an older load is dropped. What came into
    /// or left the folders an operation changed grows or sinks.
    pub(super) fn set_tree(&mut self, vcx: &mut ViewMut<'_>, generation: u64, tree: Arc<Tree>, tags: NodeTags) {
        if generation != vcx.core.content().load_generation() {
            return;
        }
        self.fsn.states.set_node_tags(tags);
        let key = self.key(&vcx.read());
        let sight = Sight { stage: &self.stage, survey: &self.survey };
        self.fx.live.new_tree(&vcx.read(), sight, key, &tree);
        // The filter keeps the subfolders with matches below them, which only the scan knows.
        let keep = Rc::new(TreeKeep(Arc::clone(&tree)));
        vcx.request(ListRequest::KeepWhileFiltering(Some(KeptFolders { mode: LANDSCAPE, keep })));
        self.survey.set_tree(tree);
        self.picked.clear();
        if vcx.is_filtered() {
            vcx.request(ListRequest::RebuildView);
        }
    }
}

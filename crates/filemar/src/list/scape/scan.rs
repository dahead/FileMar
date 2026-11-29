//! The landscape's subfolder scan on a worker (core `scape::scan`): started once the shown folder is read
//! (again after a refresh, and after an operation changed a folder below it), cancelled when the list moves on;
//! the result replaces the scene's subfolder contents. The same worker first reads the parent folder for the
//! hinterland (core `scape::behind`). The FSN view scans the whole tree up to its budget (core `scape::fsn::LIMITS`)
//! and has no hinterland; it does not enter linked subfolders and takes the tags the tag index knows below the
//! folder along. Search results, archives and virtual folders are not scanned.

use super::super::receive::Async;
use super::super::scan_job::ScanJob;
use super::Scape;
use crate::list::view_cx::{ListRequest, ViewMut};
use filemar_core::settings::ViewMode;
use filemar_scenes::scape::{self, Hinterland, Limits, MAX_ROOT_DIRS, Tree, scan};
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

/// What a scan is for: a load generation, for the FSN view or the landscape.
#[derive(Clone, Copy, PartialEq, Eq)]
struct ScanFor {
    load: u64,
    fsn: bool,
}

/// A running or finished scan.
#[derive(Default)]
pub(in crate::list) struct ScanState {
    job: ScanJob<ScanFor>,
    /// The next scan is only for the subfolders (after an operation): the parent folder stays as read.
    keep_behind: bool,
}

impl Scape {
    /// Starts the scan of the shown folder's subfolders when it is due.
    pub(super) fn scan(&mut self, vcx: &mut ViewMut<'_>) {
        let (generation, fsn) = (vcx.core.content().load_generation(), vcx.core.mode() == ViewMode::Fsn);
        if vcx.is_loading() || self.survey.scan.job.fits(ScanFor { load: generation, fsn }) {
            return;
        }
        self.survey.scan.job.restart();
        self.survey.scan.job.set_source(Some(ScanFor { load: generation, fsn }));
        if vcx.in_search() || !vcx.core.place().kind().items_local() {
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
        let parent = !std::mem::take(&mut self.survey.scan.keep_behind) && vcx.core.folder().parent().is_some() && !fsn;
        if tops.is_empty() && !parent {
            return;
        }
        let (_, control) = self.survey.scan.job.start();
        let limits = Limits {
            show_hidden: vcx.core.shown().show_hidden(),
            ..if fsn { scape::LIMITS } else { Limits::default() }
        };
        let (send, reader, root) =
            (vcx.core.link().sender(), filemar_platform::current().dir_reader(), vcx.core.folder().to_path_buf());
        let _ = crate::worker::start("scape-scan", move || {
            if parent && let Ok(Some(h)) = scape::read_hinterland(&root, reader.as_ref(), limits.show_hidden, &control)
            {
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
    pub(in crate::list) fn set_behind(&mut self, vcx: &mut ViewMut<'_>, generation: u64, behind: Arc<Hinterland>) {
        if generation != vcx.core.content().load_generation() {
            return;
        }
        self.survey.behind = Some(behind);
        self.survey.tree_version += 1;
    }

    /// A scan arrived from the worker with the tags of its nodes; one for an older load is dropped.
    pub(in crate::list) fn set_tree(
        &mut self,
        vcx: &mut ViewMut<'_>,
        generation: u64,
        tree: Arc<Tree>,
        tags: NodeTags,
    ) {
        if generation != vcx.core.content().load_generation() {
            return;
        }
        self.set_node_tags(tags);
        self.survey.scan.job.finish();
        self.live_tree(vcx, &tree);
        self.survey.tree = Some(tree);
        self.survey.tree_version += 1;
        self.picked.clear();
        // The filter keeps the subfolders with matches below them, which only the scan knows.
        if vcx.is_filtered() {
            vcx.request(ListRequest::RebuildView);
        }
    }

    /// Scans the subfolders again at the next frame (an operation changed a folder below the shown one).
    pub(super) fn rescan(&mut self) {
        self.survey.scan.job.set_source(None);
        self.survey.scan.keep_behind = true;
    }

    /// The list shows another folder: the old scan stops and its contents go.
    pub(super) fn forget_scan(&mut self) {
        self.survey.scan.job.restart();
        self.survey.scan.job.set_source(None);
        self.survey.scan.keep_behind = false;
        if self.survey.tree.take().is_some() | self.survey.behind.take().is_some() {
            self.survey.tree_version += 1;
        }
        self.picked.clear();
    }
}

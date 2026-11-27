//! Copy and move: per source the same-folder, into-itself, same-file and conflict rules, folder merging, rename
//! first for moves with copy + delete as fallback across volumes. Copying the items themselves is
//! [`super::transfer_copy`].

use super::count::{Counts, counted};
use super::scan::{Totals, is_link, totals};
use super::{Conflict, FileIdentity, OpContext, OpKind, OpOutcome, OpRequest, Phase, Progress, Resolution};
use crate::control::Control;
use crate::dir_reader::meta_from_std;
use crate::i18n::t;
use crate::naming::unique_name;
use std::fs::{self, Metadata};
use std::io;
use std::path::{Path, PathBuf};

pub fn run(
    request: &OpRequest,
    target: &Path,
    ctx: &OpContext,
    control: &Control,
    progress: &Progress,
    outcome: &mut OpOutcome,
) {
    let sources: Vec<&Path> = request.sources.iter().map(PathBuf::as_path).collect();
    progress.set_totals(0, 0);
    progress.set_phase(Phase::Running);
    counted(&sources, control, progress, |counts| {
        let mut transfer = Transfer::new(request.kind == OpKind::Move, ctx, control, progress, outcome, counts);
        for (i, src) in sources.iter().enumerate() {
            if control.checkpoint().is_err() {
                break;
            }
            transfer.top_level(src, target, i);
        }
    });
}

/// Copies every `(source, destination)` pair: the destination is the new full path (another name, also in the
/// source's own folder). Conflicts, folder merging and the into-itself rule are as for a copy; a destination equal to
/// its source gets a free " - Copy" name. The destination's folder must exist.
pub fn copy_as(pairs: &[(PathBuf, PathBuf)], ctx: &OpContext, control: &Control, progress: &Progress) -> OpOutcome {
    transfer_as(false, pairs, ctx, control, progress)
}

/// Moves every `(source, destination)` pair to its new full path, by the rules of [`copy_as`] (rename first, copy +
/// delete across volumes).
pub fn move_as(pairs: &[(PathBuf, PathBuf)], ctx: &OpContext, control: &Control, progress: &Progress) -> OpOutcome {
    transfer_as(true, pairs, ctx, control, progress)
}

fn transfer_as(
    moving: bool,
    pairs: &[(PathBuf, PathBuf)],
    ctx: &OpContext,
    control: &Control,
    progress: &Progress,
) -> OpOutcome {
    let mut outcome = OpOutcome::default();
    let sources: Vec<&Path> = pairs.iter().map(|(s, _)| s.as_path()).collect();
    progress.set_totals(0, 0);
    progress.set_phase(Phase::Running);
    counted(&sources, control, progress, |counts| {
        let mut transfer = Transfer::new(moving, ctx, control, progress, &mut outcome, counts);
        for (i, (src, dest)) in pairs.iter().enumerate() {
            if control.checkpoint().is_err() {
                break;
            }
            transfer.top_level_as(src, dest, i);
        }
    });
    outcome
}

/// The identities of a target folder and of the folders above it.
struct FolderIds {
    folder: PathBuf,
    own: Option<FileIdentity>,
    chain: Vec<FileIdentity>,
}

pub(super) struct Transfer<'a> {
    pub(super) moving: bool,
    pub(super) ctx: &'a OpContext,
    pub(super) control: &'a Control,
    pub(super) progress: &'a Progress,
    pub(super) outcome: &'a mut OpOutcome,
    /// The count of the top-level sources, made meanwhile on a thread of its own.
    counts: &'a Counts,
    /// Decision chosen with "for all".
    for_all: Option<Resolution>,
    /// Of the target folder asked about last (one per operation, except for copies to new names).
    folder_ids: Option<FolderIds>,
    /// What a move across volumes copied of the current item (files before their folders): all that
    /// [`Transfer::delete_source`] may remove, so items that appeared in the source meanwhile stay.
    pub(super) copied: Vec<PathBuf>,
}

impl<'a> Transfer<'a> {
    fn new(
        moving: bool,
        ctx: &'a OpContext,
        control: &'a Control,
        progress: &'a Progress,
        outcome: &'a mut OpOutcome,
        counts: &'a Counts,
    ) -> Self {
        Transfer {
            moving,
            ctx,
            control,
            progress,
            outcome,
            counts,
            for_all: None,
            folder_ids: None,
            copied: Vec::new(),
        }
    }

    fn top_level(&mut self, src: &Path, target: &Path, i: usize) {
        let Ok(meta) = src.symlink_metadata() else { return self.outcome.error(src, t("common.not_found")) };
        let Some(name) = src.file_name() else {
            return self.outcome.error(src, t("ops.cannot_copy_move_root"));
        };
        if self.inside_itself(src, &meta, target) {
            return self.outcome.error(src, t("ops.cannot_copy_move_folder"));
        }
        if self.same_folder(src, target) {
            if self.moving {
                self.done_uncopied(Some(i), Totals::default); // moving into its own folder does nothing
                return;
            }
            let dest = unique_name(target, name, meta.is_dir(), " - Copy");
            if self.copy_tree(src, &dest, &meta) || dest.symlink_metadata().is_ok() {
                self.outcome.created.push(dest);
            }
            return;
        }
        self.item(src, &target.join(name), &meta, Some(i));
    }

    fn top_level_as(&mut self, src: &Path, dest: &Path, i: usize) {
        let Ok(meta) = src.symlink_metadata() else { return self.outcome.error(src, t("common.not_found")) };
        let case = self.ctx.case;
        let (Some(folder), Some(name)) = (dest.parent().filter(|p| p.is_dir()), dest.file_name()) else {
            self.done_uncopied(Some(i), Totals::default);
            return self.outcome.error(src, t("ops.target_folder_not_found"));
        };
        if case.path_key(src) == case.path_key(dest) {
            let dest = unique_name(folder, name, meta.is_dir(), " - Copy");
            if self.copy_tree(src, &dest, &meta) || dest.symlink_metadata().is_ok() {
                self.outcome.created.push(dest);
            }
            return;
        }
        if self.inside_itself(src, &meta, folder) {
            self.done_uncopied(Some(i), Totals::default);
            return self.outcome.error(src, t("ops.cannot_copy_move_folder"));
        }
        self.item(src, dest, &meta, Some(i));
    }

    /// The identities of `folder` and its parents, read once per target folder.
    fn folder_ids(&mut self, folder: &Path) -> &FolderIds {
        if self.folder_ids.as_ref().is_none_or(|ids| ids.folder != folder) {
            let files = &self.ctx.files;
            // The folders above where `folder` really is, not above a link that leads there.
            let real = fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
            let chain = real.ancestors().filter_map(|a| files.identity(a)).collect();
            self.folder_ids = Some(FolderIds { folder: folder.to_path_buf(), own: files.identity(folder), chain });
        }
        self.folder_ids.as_ref().expect("set above")
    }

    /// The folder `src` would be copied into `folder` inside itself: by the path's text, or because `folder` leads
    /// into `src` through a link.
    fn inside_itself(&mut self, src: &Path, meta: &Metadata, folder: &Path) -> bool {
        if !meta.is_dir() {
            return false;
        }
        if self.ctx.case.is_under(folder, src) {
            return true;
        }
        if is_link(meta) {
            return false;
        }
        self.ctx.files.identity(src).is_some_and(|id| self.folder_ids(folder).chain.contains(&id))
    }

    /// `target` is the folder `src` lies in, by the path's text or reached through a link.
    fn same_folder(&mut self, src: &Path, target: &Path) -> bool {
        let Some(parent) = src.parent() else { return false };
        let case = self.ctx.case;
        if case.path_key(parent) == case.path_key(target) {
            return true;
        }
        let own = self.folder_ids(target).own;
        own.is_some() && self.ctx.files.identity(parent) == own
    }

    /// Both paths lead to one file or folder (a hard link, a link in the path, a link to the other one).
    fn same_item(&self, a: &Path, b: &Path) -> bool {
        let files = &self.ctx.files;
        files.identity(a).is_some_and(|id| files.identity(b) == Some(id))
    }

    pub(super) fn done(&self, size: Totals) {
        self.progress.add_bytes(size.bytes);
        self.progress.add_items(size.items);
    }

    /// Books an item finished without copying it as done: a top-level source (`top`, its index) by what was counted
    /// of it, an item below one by `below`.
    fn done_uncopied(&self, top: Option<usize>, below: impl FnOnce() -> Totals) {
        match top {
            Some(i) => {
                if let Some(size) = self.counts.settle(i) {
                    self.done(size);
                }
            }
            None => self.done(below()),
        }
    }

    /// Copies or moves `src` to `dest`; `top`: the index of a top-level source.
    fn item(&mut self, src: &Path, dest: &Path, meta: &Metadata, top: Option<usize>) {
        self.progress.set_current(src);
        let Ok(dest_meta) = dest.symlink_metadata() else {
            return self.transfer_new(src, dest, meta, top);
        };
        if self.same_item(src, dest) {
            // Replacing would destroy the only copy; merging would walk the folder into itself.
            self.done_uncopied(top, || totals(src, self.control).0);
            return self.outcome.error(src, t("ops.source_target_same_item"));
        }
        if meta.is_dir() && !is_link(meta) && dest_meta.is_dir() && !is_link(&dest_meta) {
            return self.merge(src, dest);
        }
        if meta.is_dir() != dest_meta.is_dir() {
            self.done_uncopied(top, || totals(src, self.control).0);
            return self.outcome.error(src, t("ops.file_folder_have_same"));
        }
        let conflict = Conflict {
            source: src.to_path_buf(),
            target: dest.to_path_buf(),
            source_meta: meta_from_std(meta),
            target_meta: meta_from_std(&dest_meta),
        };
        let Some(resolution) = self.decide(&conflict) else { return };
        match resolution {
            Resolution::Skip => self.done_uncopied(top, || Totals { bytes: meta.len(), items: 1 }),
            Resolution::Replace => self.file(src, dest, meta, Some(&dest_meta)),
            Resolution::KeepBoth => {
                let name = dest.file_name().unwrap_or_default();
                let free = unique_name(dest.parent().unwrap_or(dest), name, false, "");
                self.file(src, &free, meta, None);
                if !self.moving && free.symlink_metadata().is_ok() {
                    self.outcome.created.push(free);
                }
            }
        }
    }

    fn decide(&mut self, conflict: &Conflict) -> Option<Resolution> {
        if let Some(r) = self.for_all {
            return Some(r);
        }
        self.progress.set_phase(Phase::Conflict);
        let decision = self.ctx.conflicts.resolve(conflict);
        self.progress.set_phase(Phase::Running);
        match decision {
            Some(d) => {
                if d.for_all {
                    self.for_all = Some(d.resolution);
                }
                Some(d.resolution)
            }
            None => {
                self.control.cancel();
                None
            }
        }
    }

    /// `dest` does not exist: rename (moves) or copy the whole subtree.
    fn transfer_new(&mut self, src: &Path, dest: &Path, meta: &Metadata, top: Option<usize>) {
        if self.moving {
            match fs::rename(src, dest) {
                Ok(()) => {
                    self.done_uncopied(top, || totals(dest, self.control).0);
                    self.outcome.moved.push((src.to_path_buf(), dest.to_path_buf()));
                    return;
                }
                Err(e) if e.kind() != io::ErrorKind::CrossesDevices => return self.outcome.error(src, e.to_string()),
                Err(_) => {} // other volume: copy, then delete
            }
        }
        self.copied.clear();
        let copied = self.copy_tree(src, dest, meta);
        if !self.moving {
            if copied || dest.symlink_metadata().is_ok() {
                self.outcome.created.push(dest.to_path_buf());
            }
        } else if copied {
            self.delete_source(src, dest);
        }
    }

    /// Both are folders: move or copy the children one by one, then remove the emptied source (moves).
    fn merge(&mut self, src: &Path, dest: &Path) {
        self.progress.add_items(1);
        let entries = match fs::read_dir(src) {
            Ok(entries) => entries,
            Err(e) => return self.outcome.error(src, e.to_string()),
        };
        for entry in entries.filter_map(Result::ok) {
            if self.control.checkpoint().is_err() {
                return;
            }
            let path = entry.path();
            match path.symlink_metadata() {
                Ok(meta) => self.item(&path, &dest.join(entry.file_name()), &meta, None),
                Err(e) => self.outcome.error(&path, e.to_string()),
            }
        }
        if self.moving {
            let _ = fs::remove_dir(src); // only succeeds when everything was moved
        }
    }
}

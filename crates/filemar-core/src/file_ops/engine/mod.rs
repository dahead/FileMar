//! Copy, move and delete on [`Vfs`], with the rules of [`file_ops`](super) between any two file systems (this
//! computer, servers). Each top-level source has a [`Pair`] of file systems: when both are this computer, the
//! calls are the platform's [`Files`](super::Files) ones (its copy, links, folder metadata, unlock, file identity);
//! across file systems the content is streamed. A rename is tried first only within one file system; the same
//! file and a folder into itself through links are found by identity only on this computer, elsewhere by the
//! paths' text. Copying the items themselves is [`copy`], one item and its conflicts [`item`].

mod copy;
mod delete;
mod item;
mod totals;

pub(super) use copy::temp_name;
pub use delete::delete;
pub(super) use totals::add_totals;

use super::count::{Counts, counted};
use super::scan::Totals;
use super::{ConflictHandler, FileIdentity, OpContext, OpKind, OpOutcome, OpRequest, Phase, Progress, Resolution};
use crate::control::Control;
use crate::i18n::t;
use crate::naming::{CopyMark, free_name};
use crate::remote::is_remote;
use crate::vfs::{Entry, EntryKind, LocalFs, Sides, Vfs, same_fs};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use totals::totals;

/// A path of the operation on its file system (`None`: it could not be reached; the error is reported).
type Resolved = Option<(Arc<dyn Vfs>, PathBuf)>;

/// The file systems of an operation; `memo`: it counts before it works, so a server keeps its listings.
fn sides(ctx: &OpContext, memo: bool) -> Sides {
    Sides::new(Arc::new(LocalFs::new(ctx.files.clone(), ctx.case)), ctx.hub, memo)
}

fn resolve(sides: &mut Sides, path: &Path, outcome: &mut OpOutcome) -> Resolved {
    match sides.resolve(path) {
        Ok(resolved) => Some(resolved),
        Err(e) => {
            outcome.error(path, e.to_string());
            None
        }
    }
}

/// Copies or moves the sources of `request` into `target`. Every path on this computer: counted on a thread of
/// its own while the copy runs; otherwise counted first.
pub fn run(
    request: &OpRequest,
    target: &Path,
    ctx: &OpContext,
    control: &Control,
    progress: &Progress,
    outcome: &mut OpOutcome,
) {
    let local = !is_remote(target) && !request.sources.iter().any(|s| is_remote(s));
    let mut sides = sides(ctx, !local);
    let Some((dst, target)) = resolve(&mut sides, target, outcome) else { return };
    let sources: Vec<Resolved> = request.sources.iter().map(|s| resolve(&mut sides, s, outcome)).collect();
    let moving = request.kind == OpKind::Move;
    progress.set_totals(0, 0);
    progress.set_phase(Phase::Running);
    let count = |i: usize, stop: &Control| match &sources[i] {
        Some((fs, src)) if local || !moving || !renames(&**fs, src, &*dst, &target) => totals(&**fs, src, stop),
        _ => Totals::default(),
    };
    counted(sources.len(), &count, local, control, progress, |counts| {
        let pair = Pair { src: &*dst, dst: &*dst };
        let mut engine = Engine::new(moving, ctx, control, progress, outcome, counts, pair);
        for (i, source) in sources.iter().enumerate() {
            if control.checkpoint().is_err() {
                break;
            }
            let Some((fs, src)) = source else { continue };
            engine.pair = Pair { src: &**fs, dst: &*dst };
            engine.top_level(src, &target, i);
        }
    });
}

/// A move of `src` into `target` on one file system that will be a rename: nothing in the way (or its own folder).
fn renames(fs: &dyn Vfs, src: &Path, dst: &dyn Vfs, target: &Path) -> bool {
    let (Some(parent), Some(name)) = (fs.parent(src), src.file_name()) else { return false };
    same_fs(fs, dst) && (dst.same_path(parent, target) || matches!(dst.stat(&dst.join(target, name)), Ok(None)))
}

/// Moves every `(source, destination)` pair: the destination is the new full path (another name, also in the
/// source's own folder). Conflicts, folder merging and the into-itself rule are as for a move. The destination's
/// folder must exist.
pub fn move_as(pairs: &[(PathBuf, PathBuf)], ctx: &OpContext, control: &Control, progress: &Progress) -> OpOutcome {
    let mut outcome = OpOutcome::default();
    let local = !pairs.iter().any(|(src, dest)| is_remote(src) || is_remote(dest));
    let mut sides = sides(ctx, !local);
    let resolved: Vec<Option<_>> = pairs
        .iter()
        .map(|(src, dest)| {
            let src = resolve(&mut sides, src, &mut outcome)?;
            Some((src, resolve(&mut sides, dest, &mut outcome)?))
        })
        .collect();
    progress.set_totals(0, 0);
    progress.set_phase(Phase::Running);
    let count = |i: usize, stop: &Control| match &resolved[i] {
        Some(((fs, src), _)) => totals(&**fs, src, stop),
        None => Totals::default(),
    };
    counted(pairs.len(), &count, local, control, progress, |counts| {
        let local_fs = sides.local().clone();
        let pair = Pair { src: &*local_fs, dst: &*local_fs };
        let mut engine = Engine::new(true, ctx, control, progress, &mut outcome, counts, pair);
        for (i, item) in resolved.iter().enumerate() {
            if control.checkpoint().is_err() {
                break;
            }
            let Some(((src_fs, src), (dst_fs, dest))) = item else { continue };
            engine.pair = Pair { src: &**src_fs, dst: &**dst_fs };
            engine.top_level_as(src, dest, i);
        }
    });
    outcome
}

/// The file systems of a source and of its target.
#[derive(Clone, Copy)]
struct Pair<'a> {
    src: &'a dyn Vfs,
    dst: &'a dyn Vfs,
}

impl<'a> Pair<'a> {
    /// Both sides are this computer.
    fn local(&self) -> Option<&'a LocalFs> {
        match (self.src.local(), self.dst.local()) {
            (Some(src), Some(dst)) => {
                debug_assert!(std::ptr::eq(src, dst), "one LocalFs per operation");
                Some(dst)
            }
            _ => None,
        }
    }

    /// Both sides are one file system.
    fn same(&self) -> bool {
        same_fs(self.src, self.dst)
    }
}

/// The identities of a target folder and of the folders above it.
struct FolderIds {
    folder: PathBuf,
    own: Option<FileIdentity>,
    chain: Vec<FileIdentity>,
}

struct Engine<'a> {
    moving: bool,
    conflicts: &'a dyn ConflictHandler,
    control: &'a Control,
    progress: &'a Progress,
    outcome: &'a mut OpOutcome,
    /// The count of the top-level sources.
    counts: &'a Counts,
    /// Of the current top-level source.
    pair: Pair<'a>,
    /// Decision chosen with "for all".
    for_all: Option<Resolution>,
    /// Of the target folder asked about last (this computer only).
    folder_ids: Option<FolderIds>,
    /// What a move by copying copied of the current item (files before their folders): all that
    /// [`Engine::delete_source`] may remove, so items that appeared in the source meanwhile stay.
    copied: Vec<PathBuf>,
    /// What each of `copied` is, for a source on a server (this computer looks at each item when it removes it).
    copied_kinds: Vec<EntryKind>,
}

impl<'a> Engine<'a> {
    fn new(
        moving: bool,
        ctx: &'a OpContext,
        control: &'a Control,
        progress: &'a Progress,
        outcome: &'a mut OpOutcome,
        counts: &'a Counts,
        pair: Pair<'a>,
    ) -> Self {
        Engine {
            moving,
            conflicts: &*ctx.conflicts,
            control,
            progress,
            outcome,
            counts,
            pair,
            for_all: None,
            folder_ids: None,
            copied: Vec::new(),
            copied_kinds: Vec::new(),
        }
    }

    /// What the source `src` is; `None` (reported) when it cannot be found.
    fn source_entry(&mut self, src: &Path) -> Option<Entry> {
        match self.pair.src.stat(src) {
            Ok(Some(entry)) => return Some(entry),
            Err(e) if self.pair.src.local().is_none() => self.outcome.error(src, e.to_string()),
            _ => self.outcome.error(src, t("common.not_found")),
        }
        None
    }

    fn top_level(&mut self, src: &Path, target: &Path, i: usize) {
        let Some(meta) = self.source_entry(src) else { return };
        let (Some(_), Some(name)) = (self.pair.src.parent(src), src.file_name()) else {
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
            let dest = self.free_dest(target, name, meta.is_dir(), Some(CopyMark::current()));
            if self.copy_tree(src, &dest, &meta) || self.exists(&dest) {
                self.outcome.created.push(dest);
            }
            return;
        }
        let dest = self.pair.dst.join(target, name);
        self.item(src, &dest, &meta, Some(i));
    }

    fn top_level_as(&mut self, src: &Path, dest: &Path, i: usize) {
        let Some(meta) = self.source_entry(src) else { return };
        let dst = self.pair.dst;
        let (Some(folder), Some(name)) = (dst.parent(dest).filter(|f| self.is_folder(f)), dest.file_name()) else {
            self.done_uncopied(Some(i), Totals::default);
            return self.outcome.error(src, t("ops.target_folder_not_found"));
        };
        if self.pair.same() && dst.same_path(src, dest) {
            let dest = self.free_dest(folder, name, meta.is_dir(), Some(CopyMark::current()));
            if self.copy_tree(src, &dest, &meta) || self.exists(&dest) {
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

    /// Something is at `path` on the target side.
    fn exists(&self, path: &Path) -> bool {
        matches!(self.pair.dst.stat(path), Ok(Some(_)))
    }

    /// `path` on the target side is a folder or a link to one.
    fn is_folder(&self, path: &Path) -> bool {
        let dst = self.pair.dst;
        match dst.stat(path) {
            Ok(Some(e)) => e.is_dir() || e.kind() == EntryKind::Link && dst.link_to_dir(path, &e),
            _ => false,
        }
    }

    /// The first free name for `name` in the target side's `folder`, as a full path.
    fn free_dest(&self, folder: &Path, name: &OsStr, is_dir: bool, mark: Option<CopyMark>) -> PathBuf {
        let dst = self.pair.dst;
        let free = free_name(name, is_dir, mark, |n| matches!(dst.stat(&dst.join(folder, n)), Ok(Some(_))));
        dst.join(folder, &free)
    }

    /// The identities of `folder` and its parents, read once per target folder.
    fn folder_ids(&mut self, local: &LocalFs, folder: &Path) -> &FolderIds {
        if self.folder_ids.as_ref().is_none_or(|ids| ids.folder != folder) {
            let (own, chain) = (local.identity(folder), local.ancestor_ids(folder));
            self.folder_ids = Some(FolderIds { folder: folder.to_path_buf(), own, chain });
        }
        self.folder_ids.as_ref().expect("set above")
    }

    /// The folder `src` would be copied into `folder` inside itself: by the path's text, or (this computer)
    /// because `folder` leads into `src` through a link.
    fn inside_itself(&mut self, src: &Path, meta: &Entry, folder: &Path) -> bool {
        if !meta.is_dir() || !self.pair.same() {
            return false;
        }
        if self.pair.dst.is_under(folder, src) {
            return true;
        }
        let Some(local) = self.pair.local() else { return false };
        local.identity(src).is_some_and(|id| self.folder_ids(local, folder).chain.contains(&id))
    }

    /// `target` is the folder `src` lies in, by the path's text or (this computer) reached through a link.
    fn same_folder(&mut self, src: &Path, target: &Path) -> bool {
        let Some(parent) = self.pair.src.parent(src).filter(|_| self.pair.same()) else { return false };
        if self.pair.dst.same_path(parent, target) {
            return true;
        }
        let Some(local) = self.pair.local() else { return false };
        let own = self.folder_ids(local, target).own;
        own.is_some() && local.identity(parent) == own
    }

    /// Both paths lead to one file or folder (this computer: a hard link, a link in the path, a link to the other
    /// one; elsewhere: the same path).
    fn same_item(&self, a: &Path, b: &Path) -> bool {
        match self.pair.local() {
            Some(local) => local.identity(a).is_some_and(|id| local.identity(b) == Some(id)),
            None => self.pair.same() && self.pair.dst.same_path(a, b),
        }
    }

    fn done(&self, size: Totals) {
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

    /// The totals of `path` on the source side, for booking it as done.
    fn source_totals(&self, path: &Path) -> Totals {
        totals(self.pair.src, path, self.control)
    }

    fn decide(&mut self, conflict: &super::Conflict) -> Option<Resolution> {
        if let Some(r) = self.for_all {
            return Some(r);
        }
        self.progress.set_phase(Phase::Conflict);
        let decision = self.conflicts.resolve(conflict);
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
}

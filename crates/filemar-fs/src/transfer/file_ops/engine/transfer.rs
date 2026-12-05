//! One copy or move, source by source: what each item becomes on the target (a rename, a copy, folders merged, a
//! conflict asked about), booked in the progress and the outcome. The [`Engine`] keeps what lasts from source to
//! source; each source runs on its [`Route`] as a [`Source`]. The parts: [`ConflictAsk`] asks about conflicts, the
//! route refuses a folder into itself and finds the source's own folder (with the [`Planner`] on this computer),
//! [`Copier`] copies, and after a move by copying [`remove::remove_copied`] removes the source.

use super::ask::ConflictAsk;
use super::copier::Copier;
use super::cx::Cx;
use super::paths::{dest_in, error_at, exists, free_dest, is_folder, shown};
use super::planner::Planner;
use super::remove;
use super::route::{DstPath, Local, Moves, Route, SrcPath};
use crate::control::{Cancelled, Control};
use crate::path::{CopyMark, LocalPath, NameShape};
use crate::transfer::file_ops::conflict::{Conflict, Resolution};
use crate::transfer::file_ops::count::Counts;
use crate::transfer::file_ops::op::{OpContext, OpOutcome, TransferMode};
use crate::transfer::file_ops::progress::Progress;
use crate::transfer::file_ops::totals::{Totals, totals};
use crate::vfs::{Entry, EntryKind, FolderReads, Vfs, VfsPath};
use filemar_i18n::t;
use std::ffi::OsStr;
use std::io;

pub(super) struct Engine<'a> {
    cx: Cx<'a>,
    /// The count of the top-level sources.
    counts: &'a Counts,
    outcome: &'a mut OpOutcome,
    ask: ConflictAsk<'a>,
    planner: Planner,
}

impl<'a> Engine<'a> {
    pub(super) fn new(
        mode: TransferMode,
        ctx: &'a OpContext,
        control: &'a Control,
        progress: &'a Progress,
        outcome: &'a mut OpOutcome,
        counts: &'a Counts,
    ) -> Self {
        Engine {
            cx: Cx { control, progress, mode },
            counts,
            outcome,
            ask: ConflictAsk::new(&*ctx.conflicts),
            planner: Planner::default(),
        }
    }

    /// Copies or moves the top-level source `i` (`src`) into the folder `target`.
    pub(super) fn top_level<R: Route>(&mut self, route: R, src: &SrcPath<R>, target: &DstPath<R>, i: usize) {
        self.source(route).top_level(src, target, i);
    }

    /// Moves the top-level source `i` (`src`) to the new path `dest`.
    pub(super) fn top_level_as(&mut self, route: Local<'_>, src: &LocalPath, dest: &LocalPath, i: usize) {
        self.source(route).top_level_as(src, dest, i);
    }

    fn source<R: Route>(&mut self, route: R) -> Source<'_, 'a, R> {
        Source {
            route,
            cx: self.cx,
            counts: self.counts,
            outcome: self.outcome,
            ask: &mut self.ask,
            planner: &mut self.planner,
            copier: Copier::new(route),
        }
    }
}

/// One top-level source on its route.
struct Source<'e, 'a, R: Route> {
    route: R,
    cx: Cx<'a>,
    counts: &'a Counts,
    outcome: &'e mut OpOutcome,
    ask: &'e mut ConflictAsk<'a>,
    planner: &'e mut Planner,
    copier: Copier<R>,
}

impl<R: Route> Source<'_, '_, R> {
    fn src_error(&mut self, path: &SrcPath<R>, message: impl Into<String>) {
        self.outcome.errors.push(error_at(self.route.src(), path, message));
    }

    fn dst_error(&mut self, path: &DstPath<R>, message: impl Into<String>) {
        self.outcome.errors.push(error_at(self.route.dst(), path, message));
    }

    /// What the source `src` is; `None` (reported) when it cannot be found.
    fn source_entry(&mut self, src: &SrcPath<R>) -> Option<Entry> {
        match self.route.src().stat(src) {
            Ok(Some(entry)) => return Some(entry),
            Ok(None) => self.src_error(src, t("common.not_found")),
            Err(e) => self.src_error(src, e.to_string()),
        }
        None
    }

    fn top_level(&mut self, src: &SrcPath<R>, target: &DstPath<R>, i: usize) {
        let Some(meta) = self.source_entry(src) else { return };
        let (Some(_), Some(name)) = (src.folder(), src.leaf()) else {
            self.done_uncopied(Some(i), Totals::default);
            return self.src_error(src, t("ops.cannot_copy_move_root"));
        };
        if self.route.inside_itself(self.planner, src, &meta, target) {
            self.done_uncopied(Some(i), Totals::default);
            return self.src_error(src, t("ops.cannot_copy_move_folder"));
        }
        if self.route.same_folder(self.planner, src, target) {
            match self.cx.mode {
                TransferMode::Copy => {}
                TransferMode::Move => return self.done_uncopied(Some(i), Totals::default), // into its own folder
            }
            return self.copy_beside(src, target, name, &meta);
        }
        match target.child(name) {
            Ok(dest) => self.item(src, &dest, &meta, Some(i)),
            Err(e) => {
                self.done_uncopied(Some(i), Totals::default);
                self.src_error(src, e.to_string());
            }
        }
    }

    /// Copies `src` (`meta`) into `folder` under the first free name for `name` with the copy mark.
    fn copy_beside(&mut self, src: &SrcPath<R>, folder: &DstPath<R>, name: &OsStr, meta: &Entry) {
        let dst = self.route.dst();
        let dest = match free_dest(dst, folder, name, meta.kind().name_shape(), Some(CopyMark::current())) {
            Ok(dest) => dest,
            Err(e) => return self.src_error(src, e.to_string()),
        };
        if self.copier.copy_tree(self.cx, self.outcome, src, &dest, meta) || exists(dst, &dest) {
            self.outcome.created.push(shown(dst, &dest));
        }
    }

    /// Copies or moves `src` to `dest`; `top`: the index of a top-level source.
    fn item(&mut self, src: &SrcPath<R>, dest: &DstPath<R>, meta: &Entry, top: Option<usize>) {
        let route = self.route;
        let dst = route.dst();
        self.cx.progress.set_current(&shown(route.src(), src));
        let dest_meta = match dst.stat(dest) {
            Ok(Some(found)) => found,
            Ok(None) => return self.transfer_new(src, dest, meta, top),
            Err(e) => return self.dst_error(dest, e.to_string()),
        };
        if route.same_item(src, dest) {
            // Replacing would destroy the only copy; merging would walk the folder into itself.
            self.done_uncopied(top, || self.source_totals(src));
            return self.src_error(src, t("ops.source_target_same_item"));
        }
        if meta.is_dir() && dst.takes_folder(dest, &dest_meta) {
            return self.merge(src, dest);
        }
        if meta.is_dir() != dest_meta.is_dir() {
            self.done_uncopied(top, || self.source_totals(src));
            return self.src_error(src, t("ops.file_folder_have_same"));
        }
        let conflict = Conflict {
            source: shown(route.src(), src),
            target: shown(dst, dest),
            source_meta: meta.item_meta(),
            target_meta: dest_meta.item_meta(),
            place: route.place(),
        };
        let Some(resolution) = self.ask.decide(&conflict, self.cx.control, self.cx.progress) else { return };
        match resolution {
            Resolution::Skip => self.done_uncopied(top, || Totals::one(meta)),
            Resolution::Replace => self.file(src, dest, meta, Some(&dest_meta)),
            Resolution::KeepBoth => {
                let free = match (dest.folder(), dest.leaf()) {
                    (Some(folder), Some(name)) => free_dest(dst, &folder, name, NameShape::File, None),
                    _ => Err(io::ErrorKind::InvalidInput.into()),
                };
                let free = match free {
                    Ok(free) => free,
                    Err(e) => return self.dst_error(dest, e.to_string()),
                };
                self.file(src, &free, meta, None);
                if self.cx.mode == TransferMode::Copy && exists(dst, &free) {
                    self.outcome.created.push(shown(dst, &free));
                }
            }
        }
    }

    /// `dest` does not exist: rename (moves on one file system) or copy the whole subtree.
    fn transfer_new(&mut self, src: &SrcPath<R>, dest: &DstPath<R>, meta: &Entry, top: Option<usize>) {
        let route = self.route;
        if self.cx.mode == TransferMode::Move && route.moves() == Moves::ByRename {
            // Where the count's listings are kept, they are keyed by the source's paths: counted there before they
            // move.
            let kept = route.src().folder_reads() == FolderReads::Twice;
            let before = (top.is_none() && kept).then(|| self.source_totals(src));
            match route.rename(src, dest) {
                Ok(()) => {
                    let control = self.cx.control;
                    self.done_uncopied(top, || before.unwrap_or_else(|| totals(route.dst(), dest, control)));
                    self.outcome.moved.push((shown(route.src(), src), shown(route.dst(), dest)));
                    return;
                }
                Err(e) if e.kind() != io::ErrorKind::CrossesDevices => return self.src_error(src, e.to_string()),
                Err(_) => {} // other volume: copy, then delete
            }
        }
        self.copier.clear();
        let copied = self.copier.copy_tree(self.cx, self.outcome, src, dest, meta);
        match self.cx.mode {
            TransferMode::Copy if copied || exists(route.dst(), dest) => {
                self.outcome.created.push(shown(route.dst(), dest));
            }
            TransferMode::Move if copied => self.delete_source(src, dest),
            TransferMode::Copy | TransferMode::Move => {}
        }
    }

    /// Both are folders: move or copy the children one by one, then remove the emptied source (moves).
    fn merge(&mut self, src: &SrcPath<R>, dest: &DstPath<R>) {
        self.cx.progress.add_items(1);
        let route = self.route;
        let (src_fs, control) = (route.src(), self.cx.control);
        let mut stopped = false;
        let listed = src_fs.list(
            src,
            &mut |path, entry| {
                if stopped || control.checkpoint().is_err() {
                    stopped = true;
                    return;
                }
                match entry.and_then(|meta| Ok((dest_in(path, dest)?, meta))) {
                    Ok((child, meta)) => self.item(path, &child, &meta, None),
                    Err(e) => self.src_error(path, e.to_string()),
                }
            },
            control,
        );
        match listed {
            Err(e) if !Cancelled::is(&e) => return self.src_error(src, e.to_string()),
            Err(_) => return,
            Ok(()) if stopped => return,
            Ok(()) => {}
        }
        match self.cx.mode {
            TransferMode::Copy => {}
            TransferMode::Move => _ = src_fs.remove(src, EntryKind::Dir), // only succeeds when everything was moved
        }
    }

    /// One file or link onto `dest`; `replace` is what is there and has to go.
    fn file(&mut self, src: &SrcPath<R>, dest: &DstPath<R>, meta: &Entry, replace: Option<&Entry>) {
        let route = self.route;
        if self.cx.mode == TransferMode::Move && route.moves() == Moves::ByRename {
            if let Some(old) = replace {
                route.dst().unlock(dest, old);
            }
            let moved = match replace {
                Some(_) => route.replace(src, dest),
                None => route.rename(src, dest),
            };
            match moved {
                Ok(()) => {
                    self.done(Totals::one(meta));
                    self.outcome.moved.push((shown(route.src(), src), shown(route.dst(), dest)));
                    return;
                }
                Err(e) if e.kind() != io::ErrorKind::CrossesDevices => return self.src_error(src, e.to_string()),
                Err(_) => {}
            }
        }
        self.copier.clear();
        let copied = match replace {
            Some(old) => self.copier.replace(self.cx, self.outcome, src, dest, meta, old),
            None => self.copier.copy_one(self.cx, self.outcome, src, dest, meta),
        };
        if copied && self.cx.mode == TransferMode::Move {
            self.delete_source(src, dest);
        }
    }

    fn done(&self, size: Totals) {
        self.cx.progress.add_bytes(size.bytes);
        self.cx.progress.add_items(size.items);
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
    fn source_totals(&self, path: &SrcPath<R>) -> Totals {
        totals(self.route.src(), path, self.cx.control)
    }

    /// After a move by copying: removes what was copied of `src` and records the move when `src` is gone.
    fn delete_source(&mut self, src: &SrcPath<R>, dest: &DstPath<R>) {
        let route = self.route;
        remove::remove_copied(route.src(), self.copier.take(), src, shown(route.dst(), dest), self.outcome);
    }
}

impl Source<'_, '_, Local<'_>> {
    /// Moves `src` to the new path `dest` (the undo of a move: another name, also in the source's own folder).
    fn top_level_as(&mut self, src: &LocalPath, dest: &LocalPath, i: usize) {
        let Some(meta) = self.source_entry(src) else { return };
        let local = self.route.0;
        let (Some(folder), Some(name)) = (dest.folder().filter(|f| is_folder(local, f)), dest.leaf()) else {
            self.done_uncopied(Some(i), Totals::default);
            return self.src_error(src, t("ops.target_folder_not_found"));
        };
        if local.same_path(src, dest) {
            return self.copy_beside(src, &folder, name, &meta);
        }
        if self.route.inside_itself(self.planner, src, &meta, &folder) {
            self.done_uncopied(Some(i), Totals::default);
            return self.src_error(src, t("ops.cannot_copy_move_folder"));
        }
        self.item(src, dest, &meta, Some(i));
    }
}

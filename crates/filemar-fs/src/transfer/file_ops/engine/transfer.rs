//! One copy or move, source by source: what each item becomes on the target (a rename, a copy, folders merged, a
//! conflict asked about), booked in the progress and the outcome. The parts: [`ConflictAsk`] asks about conflicts,
//! [`Planner`] refuses a folder into itself and finds the source's own folder, [`Copier`] copies, and after a move
//! by copying [`remove::remove_copied`] removes the source.

use super::ask::ConflictAsk;
use super::copier::Copier;
use super::cx::Cx;
use super::pair::Pair;
use super::planner::Planner;
use super::remove;
use crate::control::{Cancelled, Control};
use crate::path::{CopyMark, NameShape};
use crate::transfer::file_ops::conflict::{Conflict, ConflictPlace, Resolution};
use crate::transfer::file_ops::count::Counts;
use crate::transfer::file_ops::op::{OpContext, OpError, OpOutcome, TransferMode};
use crate::transfer::file_ops::progress::Progress;
use crate::transfer::file_ops::totals::{Totals, totals};
use crate::vfs::{Entry, EntryKind};
use filemar_i18n::t;
use std::io;
use std::path::Path;

pub(super) struct Engine<'a> {
    cx: Cx<'a>,
    /// The count of the top-level sources.
    counts: &'a Counts,
    outcome: &'a mut OpOutcome,
    ask: ConflictAsk<'a>,
    planner: Planner,
    copier: Copier,
}

impl<'a> Engine<'a> {
    pub(super) fn new(
        mode: TransferMode,
        ctx: &'a OpContext,
        control: &'a Control,
        progress: &'a Progress,
        outcome: &'a mut OpOutcome,
        counts: &'a Counts,
        pair: Pair<'a>,
    ) -> Self {
        Engine {
            cx: Cx { pair, control, progress, mode },
            counts,
            outcome,
            ask: ConflictAsk::new(&*ctx.conflicts),
            planner: Planner::default(),
            copier: Copier::default(),
        }
    }

    /// The file systems of the next top-level source.
    pub(super) fn set_pair(&mut self, pair: Pair<'a>) {
        self.cx.pair = pair;
    }

    /// What the source `src` is; `None` (reported) when it cannot be found.
    fn source_entry(&mut self, src: &Path) -> Option<Entry> {
        match self.cx.pair.src.stat(src) {
            Ok(Some(entry)) => return Some(entry),
            Err(e) if self.cx.pair.src.local().is_none() => self.outcome.errors.push(OpError::at(src, e.to_string())),
            _ => self.outcome.errors.push(OpError::at(src, t("common.not_found"))),
        }
        None
    }

    pub(super) fn top_level(&mut self, src: &Path, target: &Path, i: usize) {
        let Some(meta) = self.source_entry(src) else { return };
        let (Some(_), Some(name)) = (self.cx.pair.src.parent(src), src.file_name()) else {
            self.done_uncopied(Some(i), Totals::default);
            return self.outcome.errors.push(OpError::at(src, t("ops.cannot_copy_move_root")));
        };
        if self.planner.inside_itself(self.cx.pair, src, &meta, target) {
            self.done_uncopied(Some(i), Totals::default);
            return self.outcome.errors.push(OpError::at(src, t("ops.cannot_copy_move_folder")));
        }
        if self.planner.same_folder(self.cx.pair, src, target) {
            match self.cx.mode {
                TransferMode::Copy => {}
                TransferMode::Move => return self.done_uncopied(Some(i), Totals::default), // into its own folder
            }
            let dest = self.cx.pair.free_dest(target, name, meta.kind().name_shape(), Some(CopyMark::current()));
            if self.copier.copy_tree(self.cx, self.outcome, src, &dest, &meta) || self.cx.pair.exists(&dest) {
                self.outcome.created.push(dest);
            }
            return;
        }
        let dest = self.cx.pair.dst.join(target, name);
        self.item(src, &dest, &meta, Some(i));
    }

    pub(super) fn top_level_as(&mut self, src: &Path, dest: &Path, i: usize) {
        let Some(meta) = self.source_entry(src) else { return };
        let dst = self.cx.pair.dst;
        let (Some(folder), Some(name)) = (dst.parent(dest).filter(|f| self.cx.pair.is_folder(f)), dest.file_name())
        else {
            self.done_uncopied(Some(i), Totals::default);
            return self.outcome.errors.push(OpError::at(src, t("ops.target_folder_not_found")));
        };
        if self.cx.pair.same() && dst.same_path(src, dest) {
            let dest = self.cx.pair.free_dest(folder, name, meta.kind().name_shape(), Some(CopyMark::current()));
            if self.copier.copy_tree(self.cx, self.outcome, src, &dest, &meta) || self.cx.pair.exists(&dest) {
                self.outcome.created.push(dest);
            }
            return;
        }
        if self.planner.inside_itself(self.cx.pair, src, &meta, folder) {
            self.done_uncopied(Some(i), Totals::default);
            return self.outcome.errors.push(OpError::at(src, t("ops.cannot_copy_move_folder")));
        }
        self.item(src, dest, &meta, Some(i));
    }

    /// Copies or moves `src` to `dest`; `top`: the index of a top-level source.
    fn item(&mut self, src: &Path, dest: &Path, meta: &Entry, top: Option<usize>) {
        self.cx.progress.set_current(src);
        let dest_meta = match self.cx.pair.dst.stat(dest) {
            Ok(Some(found)) => found,
            Ok(None) => return self.transfer_new(src, dest, meta, top),
            // This computer: what cannot be read is not in the way (the copy then says what fails).
            Err(_) if self.cx.pair.dst.local().is_some() => return self.transfer_new(src, dest, meta, top),
            Err(e) => return self.outcome.errors.push(OpError::at(dest, e.to_string())),
        };
        if self.cx.pair.same_item(src, dest) {
            // Replacing would destroy the only copy; merging would walk the folder into itself.
            self.done_uncopied(top, || self.source_totals(src));
            return self.outcome.errors.push(OpError::at(src, t("ops.source_target_same_item")));
        }
        if meta.is_dir() && (dest_meta.is_dir() || self.cx.pair.server_folder_link(dest, &dest_meta)) {
            return self.merge(src, dest);
        }
        if meta.is_dir() != dest_meta.is_dir() {
            self.done_uncopied(top, || self.source_totals(src));
            return self.outcome.errors.push(OpError::at(src, t("ops.file_folder_have_same")));
        }
        let conflict = Conflict {
            source: src.to_path_buf(),
            target: dest.to_path_buf(),
            source_meta: meta.item_meta(),
            target_meta: dest_meta.item_meta(),
            place: if self.cx.pair.local().is_some() { ConflictPlace::ThisComputer } else { ConflictPlace::Server },
        };
        let Some(resolution) = self.ask.decide(&conflict, self.cx.control, self.cx.progress) else { return };
        match resolution {
            Resolution::Skip => self.done_uncopied(top, || self.one(meta)),
            Resolution::Replace => self.file(src, dest, meta, Some(&dest_meta)),
            Resolution::KeepBoth => {
                let name = dest.file_name().unwrap_or_default();
                let free =
                    self.cx.pair.free_dest(self.cx.pair.dst.parent(dest).unwrap_or(dest), name, NameShape::File, None);
                self.file(src, &free, meta, None);
                if self.cx.mode == TransferMode::Copy && self.cx.pair.exists(&free) {
                    self.outcome.created.push(free);
                }
            }
        }
    }

    /// `dest` does not exist: rename (moves on one file system) or copy the whole subtree.
    fn transfer_new(&mut self, src: &Path, dest: &Path, meta: &Entry, top: Option<usize>) {
        if self.cx.mode == TransferMode::Move && self.cx.pair.same() {
            // A server folder's totals come from the listings kept by the count, read before they move.
            let before = (top.is_none() && self.cx.pair.local().is_none()).then(|| self.source_totals(src));
            match self.cx.pair.src.rename(src, dest) {
                Ok(()) => {
                    let (dst, control) = (self.cx.pair.dst, self.cx.control);
                    self.done_uncopied(top, || before.unwrap_or_else(|| totals(dst, dest, control)));
                    self.outcome.moved.push((src.to_path_buf(), dest.to_path_buf()));
                    return;
                }
                Err(e) if e.kind() != io::ErrorKind::CrossesDevices => {
                    return self.outcome.errors.push(OpError::at(src, e.to_string()));
                }
                Err(_) => {} // other volume: copy, then delete
            }
        }
        self.copier.clear();
        let copied = self.copier.copy_tree(self.cx, self.outcome, src, dest, meta);
        match self.cx.mode {
            TransferMode::Copy if copied || self.cx.pair.exists(dest) => self.outcome.created.push(dest.to_path_buf()),
            TransferMode::Move if copied => self.delete_source(src, dest),
            TransferMode::Copy | TransferMode::Move => {}
        }
    }

    /// Both are folders: move or copy the children one by one, then remove the emptied source (moves).
    fn merge(&mut self, src: &Path, dest: &Path) {
        self.cx.progress.add_items(1);
        let (src_fs, dst_fs, control) = (self.cx.pair.src, self.cx.pair.dst, self.cx.control);
        let mut stopped = false;
        let listed = src_fs.list(
            src,
            &mut |path, entry| {
                if stopped || control.checkpoint().is_err() {
                    stopped = true;
                    return;
                }
                match entry {
                    Ok(meta) => self.item(path, &dst_fs.join(dest, path.file_name().unwrap_or_default()), &meta, None),
                    Err(e) => self.outcome.errors.push(OpError::at(path, e.to_string())),
                }
            },
            control,
        );
        match listed {
            Err(e) if !Cancelled::is(&e) => return self.outcome.errors.push(OpError::at(src, e.to_string())),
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
    fn file(&mut self, src: &Path, dest: &Path, meta: &Entry, replace: Option<&Entry>) {
        if self.cx.mode == TransferMode::Move && self.cx.pair.same() {
            if let (Some(local), Some(old)) = (self.cx.pair.local(), replace.and_then(Entry::std)) {
                local.files().unlock(dest, old);
            }
            let moved = match replace {
                Some(_) => self.cx.pair.src.replace(src, dest),
                None => self.cx.pair.src.rename(src, dest),
            };
            match moved {
                Ok(()) => {
                    self.done(self.one(meta));
                    self.outcome.moved.push((src.to_path_buf(), dest.to_path_buf()));
                    return;
                }
                Err(e) if e.kind() != io::ErrorKind::CrossesDevices => {
                    return self.outcome.errors.push(OpError::at(src, e.to_string()));
                }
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
    /// The totals of the single file or link `meta` as the count has them: a link on this computer has no bytes
    /// (it is copied as a link), a link on a server its target's.
    fn one(&self, meta: &Entry) -> Totals {
        let link_bytes = self.cx.pair.src.local().is_none();
        let bytes = if meta.kind() == EntryKind::Link && !link_bytes { 0 } else { meta.size() };
        Totals { bytes, items: 1 }
    }

    fn source_totals(&self, path: &Path) -> Totals {
        totals(self.cx.pair.src, path, self.cx.control)
    }

    /// After a move by copying: removes what was copied of `src` and records the move when `src` is gone.
    fn delete_source(&mut self, src: &Path, dest: &Path) {
        let (copied, kinds) = self.copier.take();
        remove::remove_copied(self.cx.pair.src, copied, kinds, src, dest, self.outcome);
    }
}

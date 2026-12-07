//! Reverting an undo step. Every kind returns its inverse built from the items it actually reverted, so a partly
//! failed undo can still be redone for the part that worked.

use super::entry::UndoEntry;
use crate::folder_colors::FolderColors;
use crate::tags::TagStore;
use filemar_fs::control::Control;
use filemar_fs::path::LocalPath;
use filemar_fs::path::PathCase;
use filemar_fs::rename::Rename;
use filemar_fs::transfer::{self, FixedDecision, Move, OpCause, OpContext, OpError, Progress, Resolution, Trash};
use filemar_fs::vfs::{Files, LocalFs, Vfs};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What [`undo`] did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reverted {
    /// Everything that could not be reverted.
    pub errors: Vec<OpError>,
    /// The step that does again what was reverted (`None` when nothing was).
    pub redo: Option<UndoEntry>,
}

struct Env<'a> {
    case: PathCase,
    trash: &'a Arc<dyn Trash>,
    files: &'a Arc<dyn Files>,
    /// The file system questions and moves of the undo, through the same port as the operations.
    local: LocalFs,
    tags: &'a dyn TagStore,
    colors: Option<&'a mut FolderColors>,
    errors: Vec<OpError>,
}

/// Reverts `entry`. Folder colors (if given) follow renamed and moved folders.
pub fn undo(
    entry: &UndoEntry,
    case: PathCase,
    trash: &Arc<dyn Trash>,
    files: &Arc<dyn Files>,
    tags: &dyn TagStore,
    colors: Option<&mut FolderColors>,
) -> Reverted {
    let local = LocalFs::new(files.clone(), case);
    let mut env = Env { case, trash, files, local, tags, colors, errors: Vec::new() };
    let redo = env.revert(entry).filter(|e| !e.is_empty());
    Reverted { errors: env.errors, redo }
}

impl Env<'_> {
    fn revert(&mut self, entry: &UndoEntry) -> Option<UndoEntry> {
        match entry {
            UndoEntry::Rename { folder, renames } => Some(self.rename(folder, renames)),
            UndoEntry::Move { moves } => Some(self.moves(moves)),
            UndoEntry::Created { paths } => {
                let existing: Vec<LocalPath> = paths.iter().filter(|p| self.exists(p)).cloned().collect();
                let failed = self.trash.trash(&system_paths(&existing));
                let trashed = without(existing, &failed);
                self.errors.extend(failed);
                Some(UndoEntry::Trashed { paths: trashed })
            }
            UndoEntry::Trashed { paths } => {
                let (taken, free): (Vec<&LocalPath>, Vec<&LocalPath>) = paths.iter().partition(|p| self.exists(p));
                self.errors.extend(taken.into_iter().map(|p| OpError::new(p.to_path_buf(), OpCause::AlreadyExists)));
                let free: Vec<LocalPath> = free.into_iter().cloned().collect();
                let failed = self.trash.restore(&system_paths(&free));
                let restored = without(free, &failed);
                self.errors.extend(failed);
                Some(UndoEntry::Created { paths: restored })
            }
            UndoEntry::Batch(entries) => {
                // Undone last first; the inverse lists them in the order they were undone, so it is redone first
                // to last.
                let mut inverse: Vec<UndoEntry> =
                    entries.iter().rev().filter_map(|e| self.revert(e)).filter(|e| !e.is_empty()).collect();
                if inverse.len() == 1 { inverse.pop() } else { Some(UndoEntry::Batch(inverse)) }
            }
            UndoEntry::Tags { previous } => {
                let mut inverse = Vec::new();
                for (path, before) in previous {
                    let written = self.tags.read(path).and_then(|now| self.tags.write(path, before).map(|()| now));
                    match written {
                        Ok(now) => inverse.push((path.clone(), now)),
                        Err(e) => self.errors.push(OpError::new(path.to_path_buf(), e)),
                    }
                }
                Some(UndoEntry::Tags { previous: inverse })
            }
            UndoEntry::Linked { pairs } => {
                let (done, errors) = filemar_fs::compare::unlink(pairs, self.files.as_ref(), self.trash.as_ref());
                self.errors.extend(errors);
                Some(UndoEntry::Unlinked { pairs: done })
            }
            UndoEntry::Unlinked { pairs } => {
                let (files, trash) = (self.files.as_ref(), self.trash.as_ref());
                let (done, errors) =
                    filemar_fs::compare::link(pairs, files, trash, &Control::new(), &Progress::default());
                self.errors.extend(errors);
                Some(UndoEntry::Linked { pairs: done })
            }
            UndoEntry::SavedSearch { change, index } => {
                Some(UndoEntry::SavedSearch { change: change.reversed(), index: *index })
            }
        }
    }

    fn rename(&mut self, folder: &LocalPath, renames: &[Rename]) -> UndoEntry {
        let reversed: Vec<Rename> = renames.iter().rev().map(Rename::reversed).collect();
        let result = filemar_fs::rename::execute(folder, &reversed, self.case);
        self.errors.extend(result.errors);
        if let Some(colors) = self.colors.as_deref_mut() {
            for Rename { old, new } in &result.done {
                colors.move_path(&folder.join(old), &folder.join(new));
            }
        }
        UndoEntry::Rename { folder: folder.clone(), renames: result.done }
    }

    fn moves(&mut self, moves: &[Move<LocalPath>]) -> UndoEntry {
        let mut back = Vec::new();
        for Move { from, to } in moves.iter().rev() {
            match self.move_back(to, from) {
                Ok(()) => {
                    if let Some(c) = self.colors.as_deref_mut() {
                        c.move_path(to, from);
                    }
                    back.push(Move { from: to.clone(), to: from.clone() });
                }
                Err(cause) => self.errors.push(OpError::new(to.to_path_buf(), cause)),
            }
        }
        UndoEntry::Move { moves: back }
    }

    /// Moves `current` back to `original` (rename, or copy + delete across volumes). Never overwrites.
    fn move_back(&self, current: &LocalPath, original: &LocalPath) -> Result<(), OpCause> {
        if self.exists(original) {
            return Err(OpCause::OriginalNameTaken);
        }
        if !self.exists(current) {
            return Err(OpCause::NotFound);
        }
        let parent = original.folder().ok_or(OpCause::NoParentFolder)?;
        self.make_folders(&parent)?;
        match self.local.rename(current, original) {
            Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {}
            other => return other.map_err(OpCause::from),
        }
        // Straight to the original name (its current one may be a "keep both" name such as `x (2).txt`, and an
        // unrelated item of that name may meanwhile sit in the original folder).
        let conflicts = Arc::new(FixedDecision(Resolution::Skip));
        let (trash, files) = (self.trash.clone(), self.files.clone());
        let ctx = OpContext { case: self.case, trash, files, conflicts, hub: None };
        let one = [Move { from: current.clone(), to: original.clone() }];
        let outcome = transfer::move_as(&one, &ctx, &Control::new(), &Progress::default());
        if let Some(e) = outcome.errors.into_iter().next() {
            return Err(e.cause);
        }
        // Skipped: the original name was taken meanwhile.
        if !outcome.moved.iter().any(|m| m.from == current.as_path()) {
            return Err(OpCause::OriginalNameTaken);
        }
        Ok(())
    }

    /// Whether there is an item at `path` (a link counts, wherever it leads).
    fn exists(&self, path: &LocalPath) -> bool {
        matches!(self.local.stat(path), Ok(Some(_)))
    }

    /// Creates `folder` and the folders above it that are missing.
    fn make_folders(&self, folder: &LocalPath) -> io::Result<()> {
        if self.exists(folder) {
            return Ok(());
        }
        if let Some(parent) = folder.folder() {
            self.make_folders(&parent)?;
        }
        match self.local.make_dir(folder) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
            other => other,
        }
    }
}

/// `paths` without those `failed` names (a set, so a large undo stays linear).
fn without(paths: Vec<LocalPath>, failed: &[OpError]) -> Vec<LocalPath> {
    if failed.is_empty() {
        return paths;
    }
    let failed: std::collections::HashSet<&Path> = failed.iter().filter_map(|e| e.path.as_deref()).collect();
    paths.into_iter().filter(|p| !failed.contains(p.as_path())).collect()
}

/// The paths as the trash takes them.
fn system_paths(paths: &[LocalPath]) -> Vec<PathBuf> {
    paths.iter().map(|p| p.to_path_buf()).collect()
}

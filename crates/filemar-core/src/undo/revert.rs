//! Reverting an undo step. Every kind returns its inverse built from the items it actually reverted, so a partly
//! failed undo can still be redone for the part that worked.

use super::entry::UndoEntry;
use crate::control::Control;
use crate::file_ops::attrs::Attributes;
use crate::file_ops::{self, FixedDecision, OpContext, OpError, Progress, Resolution, Trash};
use crate::folder_colors::FolderColors;
use crate::paths::PathCase;
use crate::place::LocalPath;
use crate::tags::TagStore;
use crate::vfs::Files;
use std::ffi::OsString;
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
    attrs: &'a dyn Attributes,
    tags: &'a dyn TagStore,
    colors: Option<&'a mut FolderColors>,
    errors: Vec<OpError>,
}

/// The stores an undo step may change besides moving files: attributes and tags.
pub struct Stores<'a> {
    pub attrs: &'a dyn Attributes,
    pub tags: &'a dyn TagStore,
}

/// Reverts `entry`. Folder colors (if given) follow renamed and moved folders.
pub fn undo(
    entry: &UndoEntry,
    case: PathCase,
    trash: &Arc<dyn Trash>,
    files: &Arc<dyn Files>,
    stores: Stores<'_>,
    colors: Option<&mut FolderColors>,
) -> Reverted {
    let mut env = Env { case, trash, files, attrs: stores.attrs, tags: stores.tags, colors, errors: Vec::new() };
    let redo = env.revert(entry).filter(|e| !e.is_empty());
    Reverted { errors: env.errors, redo }
}

impl Env<'_> {
    fn revert(&mut self, entry: &UndoEntry) -> Option<UndoEntry> {
        match entry {
            UndoEntry::Rename { folder, pairs } => Some(self.rename(folder, pairs)),
            UndoEntry::Move { pairs } => Some(self.moves(pairs)),
            UndoEntry::Created { paths } => {
                let existing: Vec<PathBuf> = paths.iter().filter(|p| p.symlink_metadata().is_ok()).cloned().collect();
                let failed = self.trash.trash(&existing);
                let trashed = without(existing, &failed);
                self.errors.extend(failed);
                Some(UndoEntry::Trashed { paths: trashed })
            }
            UndoEntry::Trashed { paths } => {
                let (taken, free): (Vec<&PathBuf>, Vec<&PathBuf>) =
                    paths.iter().partition(|p| p.symlink_metadata().is_ok());
                let already = crate::i18n::t("common.already_exists");
                self.errors.extend(taken.into_iter().map(|p| OpError::new(p.clone(), already)));
                let free: Vec<PathBuf> = free.into_iter().cloned().collect();
                let failed = self.trash.restore(&free);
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
            UndoEntry::Attributes { previous } => {
                let mut inverse = Vec::new();
                for (path, change) in previous {
                    let applied = self.attrs.read(path).and_then(|now| self.attrs.apply(path, change).map(|()| now));
                    match applied {
                        Ok(now) => inverse.push((path.clone(), now.restore(change))),
                        Err(e) => self.errors.push(OpError::new(path.clone(), e.to_string())),
                    }
                }
                Some(UndoEntry::Attributes { previous: inverse })
            }
            UndoEntry::Tags { previous } => {
                let mut inverse = Vec::new();
                for (path, value) in previous {
                    let written =
                        self.tags.read(path).and_then(|now| self.tags.write(path, value.as_deref()).map(|()| now));
                    match written {
                        Ok(now) => inverse.push((path.clone(), now)),
                        Err(e) => self.errors.push(OpError::new(path.clone(), e.to_string())),
                    }
                }
                Some(UndoEntry::Tags { previous: inverse })
            }
            UndoEntry::Linked { pairs } => {
                let (done, errors) = crate::compare_files::unlink(pairs, self.files.as_ref(), self.trash.as_ref());
                self.errors.extend(errors);
                Some(UndoEntry::Unlinked { pairs: done })
            }
            UndoEntry::Unlinked { pairs } => {
                let (files, trash) = (self.files.as_ref(), self.trash.as_ref());
                let (done, errors) =
                    crate::compare_files::link(pairs, files, trash, &Control::new(), &Progress::default());
                self.errors.extend(errors);
                Some(UndoEntry::Linked { pairs: done })
            }
            UndoEntry::SavedSearch { before, after, index } => {
                Some(UndoEntry::SavedSearch { before: after.clone(), after: before.clone(), index: *index })
            }
        }
    }

    fn rename(&mut self, folder: &Path, pairs: &[(OsString, OsString)]) -> UndoEntry {
        let reversed: Vec<(OsString, OsString)> =
            pairs.iter().rev().map(|(old, new)| (new.clone(), old.clone())).collect();
        let result = crate::rename::execute(folder, &reversed, self.case);
        self.errors.extend(result.errors);
        if let Some(colors) = self.colors.as_deref_mut() {
            for (from, to) in &result.done {
                colors.move_path(&folder.join(from), &folder.join(to));
            }
        }
        UndoEntry::Rename { folder: folder.to_path_buf(), pairs: result.done }
    }

    fn moves(&mut self, pairs: &[(PathBuf, PathBuf)]) -> UndoEntry {
        let mut back = Vec::new();
        for (from, to) in pairs.iter().rev() {
            match move_back(to, from, self.case, self.trash, self.files) {
                Ok(()) => {
                    if let Some(c) = self.colors.as_deref_mut() {
                        c.move_path(to, from);
                    }
                    back.push((to.clone(), from.clone()));
                }
                Err(e) => self.errors.push(OpError::new(to.clone(), e.to_string())),
            }
        }
        UndoEntry::Move { pairs: back }
    }
}

/// `paths` without those `failed` names (a set, so a large undo stays linear).
fn without(paths: Vec<PathBuf>, failed: &[OpError]) -> Vec<PathBuf> {
    if failed.is_empty() {
        return paths;
    }
    let failed: std::collections::HashSet<&PathBuf> = failed.iter().map(|e| &e.path).collect();
    paths.into_iter().filter(|p| !failed.contains(p)).collect()
}

/// Moves `current` back to `original` (rename, or copy + delete across volumes). Never overwrites.
fn move_back(
    current: &Path,
    original: &Path,
    case: PathCase,
    trash: &Arc<dyn Trash>,
    files: &Arc<dyn Files>,
) -> io::Result<()> {
    if original.symlink_metadata().is_ok() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, crate::i18n::t("ops.original_name_taken")));
    }
    if current.symlink_metadata().is_err() {
        return Err(io::Error::new(io::ErrorKind::NotFound, crate::i18n::t("common.not_found")));
    }
    let parent = original.parent().ok_or_else(|| io::Error::other(crate::i18n::t("common.no_parent_folder")))?;
    std::fs::create_dir_all(parent)?;
    match std::fs::rename(current, original) {
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {}
        other => return other,
    }
    // Straight to the original name (its current one may be a "keep both" name such as `x (2).txt`, and an
    // unrelated item of that name may meanwhile sit in the original folder).
    let conflicts = Arc::new(FixedDecision(Resolution::Skip));
    let ctx = OpContext { case, trash: trash.clone(), files: files.clone(), conflicts, hub: None };
    // Undo entries come only from operations on this computer.
    let pair = [(LocalPath::from_system(current), LocalPath::from_system(original))];
    let outcome = file_ops::move_as(&pair, &ctx, &Control::new(), &Progress::default());
    if let Some(e) = outcome.errors.first() {
        return Err(io::Error::other(e.message.clone()));
    }
    // Skipped: the original name was taken meanwhile.
    if !outcome.moved.iter().any(|(src, _)| src == current) {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, crate::i18n::t("ops.original_name_taken")));
    }
    Ok(())
}

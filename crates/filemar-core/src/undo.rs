//! Undo stack per window (at most 50 entries). Only what actually happened is recorded. Permanent
//! deletes cannot be undone.

use crate::control::Control;
use crate::file_ops::{self, FixedDecision, OpContext, OpKind, OpOutcome, OpRequest, Progress, Resolution, Trash};
use crate::folder_colors::FolderColors;
use crate::paths::PathCase;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const MAX_UNDO: usize = 50;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UndoEntry {
    /// Renames inside one folder (single or batch): (old name, new name).
    Rename { folder: PathBuf, pairs: Vec<(String, String)> },
    /// (from, to) of moved items.
    Move { pairs: Vec<(PathBuf, PathBuf)> },
    /// Items created by copy, new folder, extract or compress; undo moves them to the trash.
    Created { paths: Vec<PathBuf> },
    /// Items moved to the trash; undo restores them.
    Trashed { paths: Vec<PathBuf> },
}

impl UndoEntry {
    /// The entry for a finished file operation, if it can be undone and changed anything.
    pub fn from_outcome(kind: OpKind, outcome: &OpOutcome) -> Option<UndoEntry> {
        let entry = match kind {
            OpKind::Copy => UndoEntry::Created { paths: outcome.created.clone() },
            OpKind::Move => UndoEntry::Move { pairs: outcome.moved.clone() },
            OpKind::Trash => UndoEntry::Trashed { paths: outcome.trashed.clone() },
            OpKind::Delete => return None,
        };
        (!entry.is_empty()).then_some(entry)
    }

    fn is_empty(&self) -> bool {
        match self {
            UndoEntry::Rename { pairs, .. } => pairs.is_empty(),
            UndoEntry::Move { pairs } => pairs.is_empty(),
            UndoEntry::Created { paths } | UndoEntry::Trashed { paths } => paths.is_empty(),
        }
    }

    /// Short description for the Edit menu ("Undo rename", ...).
    pub fn label(&self) -> &'static str {
        match self {
            UndoEntry::Rename { .. } => crate::i18n::t("Undo rename"),
            UndoEntry::Move { .. } => crate::i18n::t("Undo move"),
            UndoEntry::Created { .. } => crate::i18n::t("Undo copy"),
            UndoEntry::Trashed { .. } => crate::i18n::t("Undo delete"),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct UndoStack {
    entries: Vec<UndoEntry>,
}

impl UndoStack {
    pub fn push(&mut self, entry: UndoEntry) {
        if entry.is_empty() {
            return;
        }
        self.entries.push(entry);
        if self.entries.len() > MAX_UNDO {
            self.entries.remove(0);
        }
    }

    pub fn pop(&mut self) -> Option<UndoEntry> {
        self.entries.pop()
    }

    pub fn peek(&self) -> Option<&UndoEntry> {
        self.entries.last()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Reverts `entry`. Returns (path, message) for everything that could not be reverted.
pub fn undo(
    entry: &UndoEntry,
    case: PathCase,
    trash: &Arc<dyn Trash>,
    colors: Option<&mut FolderColors>,
) -> Vec<(PathBuf, String)> {
    let mut errors = Vec::new();
    match entry {
        UndoEntry::Rename { folder, pairs } => {
            let reversed: Vec<(String, String)> =
                pairs.iter().rev().map(|(old, new)| (new.clone(), old.clone())).collect();
            let result = crate::rename::execute(folder, &reversed, case);
            errors.extend(result.errors.into_iter().map(|(name, e)| (folder.join(name), e)));
            if let Some(colors) = colors {
                for (from, to) in &result.done {
                    colors.move_path(&folder.join(from), &folder.join(to));
                }
            }
        }
        UndoEntry::Move { pairs } => {
            let mut colors = colors;
            for (from, to) in pairs.iter().rev() {
                match move_back(to, from, case, trash) {
                    Ok(()) => {
                        if let Some(c) = colors.as_deref_mut() {
                            c.move_path(to, from);
                        }
                    }
                    Err(e) => errors.push((to.clone(), e.to_string())),
                }
            }
        }
        UndoEntry::Created { paths } => {
            let existing: Vec<PathBuf> = paths.iter().filter(|p| p.symlink_metadata().is_ok()).cloned().collect();
            errors.extend(trash.trash(&existing));
        }
        UndoEntry::Trashed { paths } => {
            for path in paths {
                if path.symlink_metadata().is_ok() {
                    errors.push((path.clone(), crate::i18n::t("Already exists").into()));
                } else if let Err(e) = trash.restore(path) {
                    errors.push((path.clone(), e.to_string()));
                }
            }
        }
    }
    errors
}

/// Moves `current` back to `original` (rename, or copy + delete across volumes). Never overwrites.
fn move_back(current: &Path, original: &Path, case: PathCase, trash: &Arc<dyn Trash>) -> io::Result<()> {
    if original.symlink_metadata().is_ok() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, crate::i18n::t("The original name is taken")));
    }
    if current.symlink_metadata().is_err() {
        return Err(io::Error::new(io::ErrorKind::NotFound, crate::i18n::t("Not found")));
    }
    let parent = original.parent().ok_or_else(|| io::Error::other("no parent folder"))?;
    std::fs::create_dir_all(parent)?;
    match std::fs::rename(current, original) {
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {}
        other => return other,
    }
    let ctx = OpContext { case, trash: trash.clone(), conflicts: Arc::new(FixedDecision(Resolution::Skip)) };
    let request =
        OpRequest { kind: OpKind::Move, sources: vec![current.to_path_buf()], target: Some(parent.to_path_buf()) };
    let outcome = file_ops::run(&request, &ctx, &Control::new(), &Progress::default());
    if let Some(e) = outcome.errors.first() {
        return Err(io::Error::other(e.message.clone()));
    }
    // The item kept its current name; restore the original one (e.g. after "keep both").
    let landed = parent.join(current.file_name().unwrap_or_default());
    if landed != original { std::fs::rename(landed, original) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_ops::NoTrash;
    use crate::folder_colors::Rgb;
    use std::fs;

    fn no_trash() -> Arc<dyn Trash> {
        Arc::new(NoTrash)
    }

    #[test]
    fn stack_is_limited() {
        let mut s = UndoStack::default();
        for i in 0..60 {
            s.push(UndoEntry::Created { paths: vec![PathBuf::from(i.to_string())] });
        }
        s.push(UndoEntry::Created { paths: vec![] });
        assert_eq!(s.len(), MAX_UNDO);
        assert_eq!(s.pop(), Some(UndoEntry::Created { paths: vec![PathBuf::from("59")] }));
    }

    #[test]
    fn undo_rename_moves_colors_back() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        fs::create_dir(d.join("new")).unwrap();
        let mut colors = FolderColors::new(PathCase::Sensitive);
        colors.set(&d.join("new"), Some(Rgb(1, 2, 3)));
        let entry = UndoEntry::Rename { folder: d.to_path_buf(), pairs: vec![("old".into(), "new".into())] };
        assert!(undo(&entry, PathCase::Sensitive, &no_trash(), Some(&mut colors)).is_empty());
        assert!(d.join("old").is_dir());
        assert_eq!(colors.get(&d.join("old")), Some(Rgb(1, 2, 3)));
    }

    #[test]
    fn undo_move() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        fs::create_dir(d.join("target")).unwrap();
        fs::write(d.join("target/a (2).txt"), "A").unwrap();
        fs::write(d.join("taken.txt"), "T").unwrap();
        fs::write(d.join("target/taken.txt"), "moved").unwrap();
        let entry = UndoEntry::Move {
            pairs: vec![
                (d.join("gone/a.txt"), d.join("target/a (2).txt")),
                (d.join("taken.txt"), d.join("target/taken.txt")),
            ],
        };
        let errors = undo(&entry, PathCase::Sensitive, &no_trash(), None);
        assert_eq!(fs::read_to_string(d.join("gone/a.txt")).unwrap(), "A", "the original folder is recreated");
        assert_eq!(errors.len(), 1, "never overwrites: {errors:?}");
        assert_eq!(fs::read_to_string(d.join("taken.txt")).unwrap(), "T");
    }

    #[test]
    fn entries_from_outcomes() {
        let outcome = OpOutcome { created: vec![PathBuf::from("x")], ..Default::default() };
        assert_eq!(
            UndoEntry::from_outcome(OpKind::Copy, &outcome),
            Some(UndoEntry::Created { paths: vec!["x".into()] })
        );
        assert_eq!(UndoEntry::from_outcome(OpKind::Delete, &outcome), None);
        assert_eq!(UndoEntry::from_outcome(OpKind::Move, &outcome), None, "nothing moved");
    }
}

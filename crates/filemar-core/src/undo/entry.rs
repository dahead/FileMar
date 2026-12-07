//! One undoable step: what a finished operation or change can be reverted by.

use crate::tags::ItemTags;
use filemar_fs::compare::LinkPair;
use filemar_fs::path::{LocalPath, Place};
use filemar_fs::rename::Rename;
use filemar_fs::search::SavedSearch;
use filemar_fs::transfer::{Move, OpKind, OpOutcome};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UndoEntry {
    /// Renames inside one folder (single or batch).
    Rename { folder: LocalPath, renames: Vec<Rename> },
    /// Moved items.
    Move { moves: Vec<Move<LocalPath>> },
    /// Items created by copy, new folder, links, extract or compress; undo moves them to the trash.
    Created { paths: Vec<LocalPath> },
    /// Items moved to the trash; undo restores them.
    Trashed { paths: Vec<LocalPath> },
    /// Steps that are undone together, the last one first (renames in several folders).
    Batch(Vec<UndoEntry>),
    /// Changed tags: per item, its tags before.
    Tags { previous: Vec<(LocalPath, ItemTags)> },
    /// Duplicates replaced with hard links to the kept files; undo restores them from the trash.
    Linked { pairs: Vec<LinkPair> },
    /// Duplicates restored after their replacement with hard links; undo (that is, redo) links them again.
    Unlinked { pairs: Vec<LinkPair> },
    /// A saved search added (`before` none), edited or deleted (`after` none) at `index` of the list; undo puts
    /// `before` back. No file changes: the window applies it to the settings.
    SavedSearch { before: Option<Box<SavedSearch>>, after: Option<Box<SavedSearch>>, index: usize },
}

impl UndoEntry {
    /// The entry for a finished file operation on this computer, if it can be undone and changed anything.
    pub(crate) fn from_outcome(kind: OpKind, outcome: &OpOutcome) -> Option<UndoEntry> {
        let entry = match kind {
            OpKind::Copy => UndoEntry::Created { paths: local_paths(&outcome.created) },
            OpKind::Move => UndoEntry::Move {
                moves: outcome
                    .moved
                    .iter()
                    .map(|m| Move { from: LocalPath::from_system(&m.from), to: LocalPath::from_system(&m.to) })
                    .collect(),
            },
            OpKind::Trash => UndoEntry::Trashed { paths: local_paths(&outcome.trashed) },
            OpKind::Delete => return None,
        };
        (!entry.is_empty()).then_some(entry)
    }

    /// Whether the step changes nothing.
    pub fn is_empty(&self) -> bool {
        match self {
            UndoEntry::Rename { renames, .. } => renames.is_empty(),
            UndoEntry::Move { moves } => moves.is_empty(),
            UndoEntry::Created { paths } | UndoEntry::Trashed { paths } => paths.is_empty(),
            UndoEntry::Batch(entries) => entries.iter().all(UndoEntry::is_empty),
            UndoEntry::Tags { previous } => previous.is_empty(),
            UndoEntry::Linked { pairs } | UndoEntry::Unlinked { pairs } => pairs.is_empty(),
            UndoEntry::SavedSearch { before, after, .. } => before == after,
        }
    }

    /// Short description for the Edit menu ("Undo rename", ...).
    pub fn label(&self) -> &'static str {
        match self {
            UndoEntry::Rename { .. } => filemar_i18n::t("ops.undo_rename"),
            UndoEntry::Move { .. } => filemar_i18n::t("ops.undo_move"),
            UndoEntry::Created { .. } => filemar_i18n::t("ops.undo_copy"),
            UndoEntry::Trashed { .. } => filemar_i18n::t("ops.undo_delete"),
            UndoEntry::Batch(entries) => entries.first().map_or(filemar_i18n::t("ops.undo_rename"), UndoEntry::label),
            UndoEntry::Tags { .. } => filemar_i18n::t("ops.undo_tags"),
            UndoEntry::Linked { .. } | UndoEntry::Unlinked { .. } => filemar_i18n::t("ops.undo_hard_links"),
            UndoEntry::SavedSearch { .. } => filemar_i18n::t("ops.undo_saved_search"),
        }
    }

    /// Every place the step changes (lists showing them reload after undo or redo).
    pub fn folders(&self) -> Vec<Place> {
        let parent = |p: &LocalPath| p.folder().map(Place::Folder);
        match self {
            UndoEntry::Rename { folder, .. } => vec![Place::Folder(folder.clone())],
            UndoEntry::Move { moves } => {
                moves.iter().flat_map(|m| [parent(&m.from), parent(&m.to)]).flatten().collect()
            }
            UndoEntry::Created { paths } => paths.iter().filter_map(parent).collect(),
            // Undo takes the items out of the trash, redo puts them back: a list showing the trash reads it again.
            UndoEntry::Trashed { paths } => paths.iter().filter_map(parent).chain([Place::Trash]).collect(),
            UndoEntry::Batch(entries) => entries.iter().flat_map(UndoEntry::folders).collect(),
            UndoEntry::Tags { previous } => previous.iter().filter_map(|(p, _)| parent(p)).collect(),
            UndoEntry::Linked { pairs } | UndoEntry::Unlinked { pairs } => pairs
                .iter()
                .filter_map(|p| p.duplicate.parent())
                .map(|p| Place::Folder(LocalPath::from_system(p)))
                .collect(),
            UndoEntry::SavedSearch { .. } => Vec::new(),
        }
    }
}

/// The paths a finished operation on this computer reports.
fn local_paths(paths: &[std::path::PathBuf]) -> Vec<LocalPath> {
    paths.iter().map(LocalPath::from_system).collect()
}

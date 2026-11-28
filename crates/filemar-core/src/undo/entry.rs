//! One undoable step: what a finished operation or change can be reverted by.

use crate::compare_files::LinkPair;
use crate::file_ops::attrs::AttrChange;
use crate::file_ops::{OpKind, OpOutcome};
use crate::saved_search::SavedSearch;
use std::ffi::OsString;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UndoEntry {
    /// Renames inside one folder (single or batch): (old name, new name).
    Rename { folder: PathBuf, pairs: Vec<(OsString, OsString)> },
    /// (from, to) of moved items.
    Move { pairs: Vec<(PathBuf, PathBuf)> },
    /// Items created by copy, new folder, links, extract or compress; undo moves them to the trash.
    Created { paths: Vec<PathBuf> },
    /// Items moved to the trash; undo restores them.
    Trashed { paths: Vec<PathBuf> },
    /// Steps that are undone together, the last one first (renames in several folders).
    Batch(Vec<UndoEntry>),
    /// Changed attributes: per item, the change that restores its previous state.
    Attributes { previous: Vec<(PathBuf, AttrChange)> },
    /// Changed tags: per item, its stored tags before (`None`: none).
    Tags { previous: Vec<(PathBuf, Option<String>)> },
    /// Duplicates replaced with hard links to the kept files; undo restores them from the trash.
    Linked { pairs: Vec<LinkPair> },
    /// Duplicates restored after their replacement with hard links; undo (that is, redo) links them again.
    Unlinked { pairs: Vec<LinkPair> },
    /// A saved search added (`before` none), edited or deleted (`after` none) at `index` of the list; undo puts
    /// `before` back. No file changes: the window applies it to the settings.
    SavedSearch { before: Option<Box<SavedSearch>>, after: Option<Box<SavedSearch>>, index: usize },
}

impl UndoEntry {
    /// The entry for a finished file operation, if it can be undone and changed anything.
    pub(crate) fn from_outcome(kind: OpKind, outcome: &OpOutcome) -> Option<UndoEntry> {
        let entry = match kind {
            OpKind::Copy => UndoEntry::Created { paths: outcome.created.clone() },
            OpKind::Move => UndoEntry::Move { pairs: outcome.moved.clone() },
            OpKind::Trash => UndoEntry::Trashed { paths: outcome.trashed.clone() },
            OpKind::Delete => return None,
        };
        (!entry.is_empty()).then_some(entry)
    }

    /// Whether the step changes nothing.
    pub fn is_empty(&self) -> bool {
        match self {
            UndoEntry::Rename { pairs, .. } => pairs.is_empty(),
            UndoEntry::Move { pairs } => pairs.is_empty(),
            UndoEntry::Created { paths } | UndoEntry::Trashed { paths } => paths.is_empty(),
            UndoEntry::Batch(entries) => entries.iter().all(UndoEntry::is_empty),
            UndoEntry::Attributes { previous } => previous.is_empty(),
            UndoEntry::Tags { previous } => previous.is_empty(),
            UndoEntry::Linked { pairs } | UndoEntry::Unlinked { pairs } => pairs.is_empty(),
            UndoEntry::SavedSearch { before, after, .. } => before == after,
        }
    }

    /// Short description for the Edit menu ("Undo rename", ...).
    pub fn label(&self) -> &'static str {
        match self {
            UndoEntry::Rename { .. } => crate::i18n::t("ops.undo_rename"),
            UndoEntry::Move { .. } => crate::i18n::t("ops.undo_move"),
            UndoEntry::Created { .. } => crate::i18n::t("ops.undo_copy"),
            UndoEntry::Trashed { .. } => crate::i18n::t("ops.undo_delete"),
            UndoEntry::Batch(entries) => entries.first().map_or(crate::i18n::t("ops.undo_rename"), UndoEntry::label),
            UndoEntry::Attributes { .. } => crate::i18n::t("ops.undo_attribute_change"),
            UndoEntry::Tags { .. } => crate::i18n::t("ops.undo_tags"),
            UndoEntry::Linked { .. } | UndoEntry::Unlinked { .. } => crate::i18n::t("ops.undo_hard_links"),
            UndoEntry::SavedSearch { .. } => crate::i18n::t("ops.undo_saved_search"),
        }
    }

    /// Every folder the step changes (lists showing them reload after undo or redo).
    pub fn folders(&self) -> Vec<PathBuf> {
        let parent = |p: &PathBuf| p.parent().map(std::path::Path::to_path_buf);
        match self {
            UndoEntry::Rename { folder, .. } => vec![folder.clone()],
            UndoEntry::Move { pairs } => pairs.iter().flat_map(|(a, b)| [parent(a), parent(b)]).flatten().collect(),
            UndoEntry::Created { paths } => paths.iter().filter_map(parent).collect(),
            // Undo takes the items out of the trash, redo puts them back: a list showing the trash reads it again.
            UndoEntry::Trashed { paths } => {
                let trash = crate::place::Place::trash().into_path();
                paths.iter().filter_map(parent).chain(std::iter::once(trash)).collect()
            }
            UndoEntry::Batch(entries) => entries.iter().flat_map(UndoEntry::folders).collect(),
            UndoEntry::Attributes { previous } => previous.iter().filter_map(|(p, _)| parent(p)).collect(),
            UndoEntry::Tags { previous } => previous.iter().filter_map(|(p, _)| parent(p)).collect(),
            UndoEntry::Linked { pairs } | UndoEntry::Unlinked { pairs } => {
                pairs.iter().filter_map(|p| parent(&p.duplicate)).collect()
            }
            UndoEntry::SavedSearch { .. } => Vec::new(),
        }
    }
}

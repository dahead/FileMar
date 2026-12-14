//! One undoable step: what a finished operation or change can be reverted by.

use crate::tags::ItemTags;
use filemar_fs::compare::LinkPair;
use filemar_fs::path::{LocalPath, Place};
use filemar_fs::rename::Rename;
use filemar_fs::search::SavedSearch;
use filemar_fs::transfer::{Move, OpError, OpKind, OpOutcome};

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
    /// A saved search changed at `index` of the list. No file changes: the window applies it to the settings.
    SavedSearch { change: SavedSearchChange, index: usize },
}

/// What kind of change an undo step reverts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UndoKind {
    Rename,
    Move,
    /// Items made (copied, new, extracted, …).
    Copy,
    /// Items moved to the trash.
    Delete,
    Tags,
    HardLinks,
    SavedSearch,
}

impl UndoKind {
    /// The change that reverting one of this kind makes: undoing a copy deletes, undoing a delete brings back.
    pub fn inverse(self) -> UndoKind {
        match self {
            UndoKind::Copy => UndoKind::Delete,
            UndoKind::Delete => UndoKind::Copy,
            other => other,
        }
    }
}

/// How a saved search changed; undo puts the search as it was before back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SavedSearchChange {
    Added(Box<SavedSearch>),
    Edited { before: Box<SavedSearch>, after: Box<SavedSearch> },
    Deleted(Box<SavedSearch>),
}

impl SavedSearchChange {
    /// The search before the change (`None`: it was added).
    pub fn before(&self) -> Option<&SavedSearch> {
        match self {
            SavedSearchChange::Added(_) => None,
            SavedSearchChange::Edited { before, .. } | SavedSearchChange::Deleted(before) => Some(before),
        }
    }

    /// The search after the change (`None`: it was deleted).
    pub fn after(&self) -> Option<&SavedSearch> {
        match self {
            SavedSearchChange::Deleted(_) => None,
            SavedSearchChange::Edited { after, .. } | SavedSearchChange::Added(after) => Some(after),
        }
    }

    /// The change that undoes this one.
    pub fn reversed(&self) -> SavedSearchChange {
        match self {
            SavedSearchChange::Added(s) => SavedSearchChange::Deleted(s.clone()),
            SavedSearchChange::Edited { before, after } => {
                SavedSearchChange::Edited { before: after.clone(), after: before.clone() }
            }
            SavedSearchChange::Deleted(s) => SavedSearchChange::Added(s.clone()),
        }
    }

    /// Whether the search is the same before and after.
    fn is_empty(&self) -> bool {
        matches!(self, SavedSearchChange::Edited { before, after } if before == after)
    }
}

impl UndoEntry {
    /// The entry for a finished file operation on this computer, if it can be undone and changed anything.
    pub(crate) fn from_outcome(kind: OpKind, outcome: &OpOutcome) -> Option<UndoEntry> {
        let entry = match kind {
            OpKind::Copy => UndoEntry::Created { paths: local_paths(&outcome.created) },
            OpKind::Move => {
                let moves = outcome
                    .moved
                    .iter()
                    .map(|m| Move { from: LocalPath::from_system(&m.from), to: LocalPath::from_system(&m.to) })
                    .collect();
                let moved = UndoEntry::Move { moves };
                // Copies a move left at the target when it stopped partway (the source stayed whole).
                match outcome.created.is_empty() {
                    true => moved,
                    false => UndoEntry::Batch(vec![moved, UndoEntry::Created { paths: local_paths(&outcome.created) }]),
                }
            }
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
            UndoEntry::SavedSearch { change, .. } => change.is_empty(),
        }
    }

    /// What the change this step reverts was (a batch: its first step's; an empty one counts as renames).
    pub fn kind(&self) -> UndoKind {
        match self {
            UndoEntry::Rename { .. } => UndoKind::Rename,
            UndoEntry::Move { .. } => UndoKind::Move,
            UndoEntry::Created { .. } => UndoKind::Copy,
            UndoEntry::Trashed { .. } => UndoKind::Delete,
            UndoEntry::Batch(entries) => entries.first().map_or(UndoKind::Rename, UndoEntry::kind),
            UndoEntry::Tags { .. } => UndoKind::Tags,
            UndoEntry::Linked { .. } | UndoEntry::Unlinked { .. } => UndoKind::HardLinks,
            UndoEntry::SavedSearch { .. } => UndoKind::SavedSearch,
        }
    }

    /// The items the change renamed, each from its old to its new path (a batch: in every folder).
    pub fn renamed(&self) -> Vec<Move<LocalPath>> {
        let mut out = Vec::new();
        self.each_renamed(&mut out);
        out
    }

    fn each_renamed(&self, out: &mut Vec<Move<LocalPath>>) {
        match self {
            UndoEntry::Rename { folder, renames } => {
                out.extend(renames.iter().map(|r| Move { from: folder.join(&r.old), to: folder.join(&r.new) }));
            }
            UndoEntry::Batch(entries) => entries.iter().for_each(|e| e.each_renamed(out)),
            _ => {}
        }
    }

    /// What a finished copy or move made: the new items (empty for every other step).
    pub fn created(&self) -> Vec<&LocalPath> {
        match self {
            UndoEntry::Created { paths } => paths.iter().collect(),
            UndoEntry::Move { moves } => moves.iter().map(|m| &m.to).collect(),
            UndoEntry::Rename { .. }
            | UndoEntry::Trashed { .. }
            | UndoEntry::Batch(_)
            | UndoEntry::Tags { .. }
            | UndoEntry::Linked { .. }
            | UndoEntry::Unlinked { .. }
            | UndoEntry::SavedSearch { .. } => Vec::new(),
        }
    }

    /// After this step was undone: the renamed or moved items that went back, each from where it was to where it
    /// is again; those `errors` name stayed. A batch's last step was undone first.
    pub fn moved_back(&self, errors: &[OpError]) -> Vec<Move<LocalPath>> {
        let mut out = Vec::new();
        self.each_moved_back(errors, &mut out);
        out
    }

    fn each_moved_back(&self, errors: &[OpError], out: &mut Vec<Move<LocalPath>>) {
        let stayed = |p: &LocalPath| errors.iter().any(|e| e.path.as_deref() == Some(p.as_path()));
        match self {
            UndoEntry::Rename { folder, renames } => {
                let back = renames.iter().map(|r| Move { from: folder.join(&r.new), to: folder.join(&r.old) });
                out.extend(back.filter(|m| !stayed(&m.from)));
            }
            UndoEntry::Move { moves } => {
                let back = moves.iter().map(|m| Move { from: m.to.clone(), to: m.from.clone() });
                out.extend(back.filter(|m| !stayed(&m.from)));
            }
            UndoEntry::Batch(entries) => entries.iter().rev().for_each(|e| e.each_moved_back(errors, out)),
            UndoEntry::Created { .. }
            | UndoEntry::Trashed { .. }
            | UndoEntry::Tags { .. }
            | UndoEntry::Linked { .. }
            | UndoEntry::Unlinked { .. }
            | UndoEntry::SavedSearch { .. } => {}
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

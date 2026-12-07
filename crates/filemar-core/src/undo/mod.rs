//! Undo and redo per window (at most 50 steps each). Only what actually happened is recorded. Permanent deletes cannot
//! be undone. Undoing a step ([`undo`]) returns its inverse, built only from what was reverted; that inverse is the
//! redo step, and redoing it returns the undo step again.

mod entry;
mod revert;
mod stack;

pub use entry::{SavedSearchChange, UndoEntry, UndoKind};
pub use revert::{Reverted, undo};
pub use stack::{HistoryStep, UndoStack};

//! The undo and redo stacks of one window, each limited to the newest entries.

use super::entry::UndoEntry;

pub(crate) const MAX_UNDO: usize = 50;

/// Which way through the steps of an undo history: back (undo) or forward again (redo).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryStep {
    Undo,
    Redo,
}

/// The undo and the redo steps of one window.
#[derive(Clone, Debug, Default)]
pub struct UndoStack {
    entries: Vec<UndoEntry>,
    redo: Vec<UndoEntry>,
}

fn push_limited(stack: &mut Vec<UndoEntry>, entry: UndoEntry) {
    if entry.is_empty() {
        return;
    }
    stack.push(entry);
    if stack.len() > MAX_UNDO {
        stack.remove(0);
    }
}

impl UndoStack {
    /// A new change: it can be undone, and what was undone before can no longer be redone.
    pub fn push(&mut self, entry: UndoEntry) {
        if !entry.is_empty() {
            self.redo.clear();
        }
        push_limited(&mut self.entries, entry);
    }

    pub fn pop(&mut self) -> Option<UndoEntry> {
        self.entries.pop()
    }

    pub fn peek(&self) -> Option<&UndoEntry> {
        self.entries.last()
    }

    /// The inverse of an undone step ([`Reverted::redo`]).
    pub fn push_redo(&mut self, entry: UndoEntry) {
        push_limited(&mut self.redo, entry);
    }

    pub fn pop_redo(&mut self) -> Option<UndoEntry> {
        self.redo.pop()
    }

    /// The inverse of a redone step: it can be undone again, the remaining redo steps stay.
    pub fn push_redone(&mut self, entry: UndoEntry) {
        push_limited(&mut self.entries, entry);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

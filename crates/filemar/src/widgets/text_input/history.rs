//! Undo and redo of a text field (Ctrl+Z, Ctrl+Y / Ctrl+Shift+Z): snapshots of the text and its selection taken
//! before each change. Typing in a row is one step that ends before a space, deleting in a row (Backspace,
//! Delete) is one step; paste, cut and a replaced selection are steps of their own; moving the caret ends a step.

use std::ops::Range;

/// Which way through the history: back to the state before a change, or forward again to the state an undo left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UndoStep {
    Undo,
    Redo,
}

/// Steps kept per field.
const LIMIT: usize = 100;

/// The text and selection of a field at one point.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Snapshot {
    pub(crate) text: String,
    pub(crate) selected: Range<usize>,
}

/// What a change does, for joining changes in a row into one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edit {
    Typing,
    Deleting,
    Other,
}

#[derive(Default)]
pub(crate) struct History {
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// The kind of the step in progress (`None`: the next change starts a new step).
    last: Option<Edit>,
}

impl History {
    /// Call before a change of `kind` to the field at `before`; `inserted` is the text it puts in.
    pub(crate) fn before(&mut self, kind: Edit, before: Snapshot, inserted: &str) {
        let continues = kind != Edit::Other
            && self.last == Some(kind)
            && before.selected.is_empty()
            && !inserted.starts_with(char::is_whitespace);
        if !continues {
            if self.undo.len() == LIMIT {
                self.undo.remove(0);
            }
            self.undo.push(before);
        }
        self.redo.clear();
        self.last = Some(kind);
    }

    /// The state to go back to from `current`, if any.
    pub(crate) fn undo(&mut self, current: Snapshot) -> Option<Snapshot> {
        let back = self.undo.pop()?;
        self.redo.push(current);
        self.last = None;
        Some(back)
    }

    /// The state an undo left, from `current`, if any.
    pub(crate) fn redo(&mut self, current: Snapshot) -> Option<Snapshot> {
        let forward = self.redo.pop()?;
        self.undo.push(current);
        self.last = None;
        Some(forward)
    }

    /// Whether there is a step to go back (`Undo`) or forward again (`Redo`).
    pub(crate) fn can(&self, step: UndoStep) -> bool {
        match step {
            UndoStep::Undo => !self.undo.is_empty(),
            UndoStep::Redo => !self.redo.is_empty(),
        }
    }

    /// The caret moved: the next change starts a new step.
    pub(crate) fn end_step(&mut self) {
        self.last = None;
    }

    /// The text was replaced from outside (a new address, a new name): nothing to undo.
    pub(crate) fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.last = None;
    }
}

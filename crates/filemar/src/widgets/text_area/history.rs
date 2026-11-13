//! Undo and redo of a [`super::TextArea`] (Ctrl+Z, Ctrl+Y / Ctrl+Shift+Z). Unlike the one-line field's snapshots, a
//! step keeps only what changed – the replaced text and what took its place – so a large file is not copied for
//! every keystroke. Typing in a row is one step that ends before a space, deleting in a row is one step; paste, cut
//! and a replaced selection are steps of their own; moving the caret ends a step.

use std::ops::Range;

/// Steps kept.
const LIMIT: usize = 500;

/// What a change does, for joining changes in a row into one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Typing,
    Deleting,
    Other,
}

/// One step: at byte `at`, `removed` was replaced by `inserted`; the selection before and after.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub at: usize,
    pub removed: String,
    pub inserted: String,
    pub before: Range<usize>,
    pub after: Range<usize>,
}

impl Change {
    /// `next` continues this step: typing right after it, or deleting right before (Backspace) or at (Delete) it.
    fn absorb(&mut self, next: &Change, kind: Edit) -> bool {
        match kind {
            Edit::Typing if next.removed.is_empty() && next.at == self.at + self.inserted.len() => {
                if next.inserted.starts_with(char::is_whitespace) {
                    return false;
                }
                self.inserted.push_str(&next.inserted);
            }
            Edit::Deleting if next.inserted.is_empty() && self.inserted.is_empty() => {
                if next.at + next.removed.len() == self.at {
                    self.removed.insert_str(0, &next.removed);
                    self.at = next.at;
                } else if next.at == self.at {
                    self.removed.push_str(&next.removed);
                } else {
                    return false;
                }
            }
            _ => return false,
        }
        self.after = next.after.clone();
        true
    }
}

#[derive(Default)]
pub struct History {
    undo: Vec<Change>,
    redo: Vec<Change>,
    /// The kind of the step in progress (`None`: the next change starts a new step).
    last: Option<Edit>,
}

impl History {
    /// Records `change` of `kind`, joining it to the step in progress where it continues it.
    pub fn record(&mut self, kind: Edit, change: Change) {
        self.redo.clear();
        let joined = kind != Edit::Other
            && self.last == Some(kind)
            && self.undo.last_mut().is_some_and(|step| step.absorb(&change, kind));
        if !joined {
            if self.undo.len() == LIMIT {
                self.undo.remove(0);
            }
            self.undo.push(change);
        }
        self.last = Some(kind);
    }

    /// The step to revert, moved to the redo list.
    pub fn undo(&mut self) -> Option<Change> {
        let step = self.undo.pop()?;
        self.redo.push(step.clone());
        self.last = None;
        Some(step)
    }

    /// The step to apply again, moved back to the undo list.
    pub fn redo(&mut self) -> Option<Change> {
        let step = self.redo.pop()?;
        self.undo.push(step.clone());
        self.last = None;
        Some(step)
    }

    /// The caret moved: the next change starts a new step.
    pub fn end_step(&mut self) {
        self.last = None;
    }

    pub fn clear(&mut self) {
        *self = History::default();
    }
}

#[cfg(test)]
mod tests {
    use super::{Change, Edit, History};

    fn typed(at: usize, s: &str) -> Change {
        Change { at, removed: String::new(), inserted: s.into(), before: at..at, after: at + s.len()..at + s.len() }
    }

    fn deleted(at: usize, s: &str) -> Change {
        Change { at, removed: s.into(), inserted: String::new(), before: at..at, after: at..at }
    }

    #[test]
    fn typing_joins_until_a_space() {
        let mut h = History::default();
        for (i, c) in "ab cd".chars().enumerate() {
            h.record(Edit::Typing, typed(i, &c.to_string()));
        }
        assert_eq!(h.undo().map(|c| c.inserted), Some(" cd".into()));
        assert_eq!(h.undo().map(|c| c.inserted), Some("ab".into()));
        assert!(h.undo().is_none());
        assert_eq!(h.redo().map(|c| c.inserted), Some("ab".into()));
    }

    #[test]
    fn backspace_and_delete_join_and_a_new_change_drops_the_redo() {
        let mut h = History::default();
        // "abcd", caret after "d": Backspace twice removes "d" then "c".
        h.record(Edit::Deleting, deleted(3, "d"));
        h.record(Edit::Deleting, deleted(2, "c"));
        let step = h.undo().unwrap();
        assert_eq!((step.at, step.removed.as_str()), (2, "cd"));
        h.record(Edit::Other, typed(0, "x"));
        assert!(h.redo().is_none());
        // Delete at one place twice.
        let mut h = History::default();
        h.record(Edit::Deleting, deleted(1, "b"));
        h.record(Edit::Deleting, deleted(1, "c"));
        assert_eq!(h.undo().map(|c| c.removed), Some("bc".into()));
        // A caret move ends the step.
        let mut h = History::default();
        h.record(Edit::Typing, typed(0, "a"));
        h.end_step();
        h.record(Edit::Typing, typed(1, "b"));
        assert_eq!(h.undo().map(|c| c.inserted), Some("b".into()));
    }
}

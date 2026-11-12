//! Undo and redo of a text field (Ctrl+Z, Ctrl+Y / Ctrl+Shift+Z): snapshots of the text and its selection taken
//! before each change. Typing in a row is one step that ends before a space, deleting in a row (Backspace,
//! Delete) is one step; paste, cut and a replaced selection are steps of their own; moving the caret ends a step.

use std::ops::Range;

/// Steps kept per field.
const LIMIT: usize = 100;

/// The text and selection of a field at one point.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub text: String,
    pub selected: Range<usize>,
}

/// What a change does, for joining changes in a row into one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Typing,
    Deleting,
    Other,
}

#[derive(Default)]
pub struct History {
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// The kind of the step in progress (`None`: the next change starts a new step).
    last: Option<Edit>,
}

impl History {
    /// Call before a change of `kind` to the field at `before`; `inserted` is the text it puts in.
    pub fn before(&mut self, kind: Edit, before: Snapshot, inserted: &str) {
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
    pub fn undo(&mut self, current: Snapshot) -> Option<Snapshot> {
        let back = self.undo.pop()?;
        self.redo.push(current);
        self.last = None;
        Some(back)
    }

    /// The state an undo left, from `current`, if any.
    pub fn redo(&mut self, current: Snapshot) -> Option<Snapshot> {
        let forward = self.redo.pop()?;
        self.undo.push(current);
        self.last = None;
        Some(forward)
    }

    /// The caret moved: the next change starts a new step.
    pub fn end_step(&mut self) {
        self.last = None;
    }

    /// The text was replaced from outside (a new address, a new name): nothing to undo.
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.last = None;
    }
}

#[cfg(test)]
mod tests {
    use super::{Edit, History, Snapshot};

    fn at(text: &str) -> Snapshot {
        Snapshot { text: text.to_owned(), selected: text.len()..text.len() }
    }

    /// Types `text` one character at a time into `field`.
    fn type_into(h: &mut History, field: &mut String, text: &str) {
        for c in text.chars() {
            h.before(Edit::Typing, at(field), &c.to_string());
            field.push(c);
        }
    }

    #[test]
    fn typing_undoes_word_by_word_and_redoes() {
        let mut h = History::default();
        let mut field = String::new();
        type_into(&mut h, &mut field, "hello world");
        assert_eq!(h.undo(at(&field)).map(|s| s.text), Some("hello".into()));
        assert_eq!(h.undo(at("hello")).map(|s| s.text), Some(String::new()));
        assert!(h.undo(at("")).is_none());
        assert_eq!(h.redo(at("")).map(|s| s.text), Some("hello".into()));
        assert_eq!(h.redo(at("hello")).map(|s| s.text), Some("hello world".into()));
        assert!(h.redo(at("hello world")).is_none());
    }

    #[test]
    fn deleting_is_its_own_step_and_a_new_change_drops_the_redo() {
        let mut h = History::default();
        let mut field = String::new();
        type_into(&mut h, &mut field, "abc");
        for _ in 0..2 {
            h.before(Edit::Deleting, at(&field), "");
            field.pop();
        }
        assert_eq!(h.undo(at(&field)).map(|s| s.text), Some("abc".into()));
        // Paste after an undo: the undone deletion cannot come back.
        h.before(Edit::Other, at("abc"), "xyz");
        assert!(h.redo(at("abcxyz")).is_none());
        // A caret move ends the typing step.
        let mut h = History::default();
        let mut field = String::new();
        type_into(&mut h, &mut field, "ab");
        h.end_step();
        type_into(&mut h, &mut field, "cd");
        assert_eq!(h.undo(at(&field)).map(|s| s.text), Some("ab".into()));
    }
}

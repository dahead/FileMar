//! The text model of a field: the text, its selection, the input method's marked text and the undo history. Each
//! change keeps the selection and the history consistent with the text; the field ([`super::TextInput`]) emits and
//! redraws after it.

use super::history::{Edit, History, Snapshot, UndoStep};
use super::selection::Selection;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation as _;

/// What a caret move does with the selection: drops it, or (Shift) grows it to the new place.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CaretMove {
    Move,
    Extend,
}

impl CaretMove {
    /// The move with modifiers `m`: Shift extends.
    pub(super) fn of(m: gpui::Modifiers) -> CaretMove {
        if m.shift {
            CaretMove::Extend
        } else {
            CaretMove::Move
        }
    }
}

#[derive(Default)]
pub(super) struct EditBuffer {
    text: String,
    selection: Selection,
    /// The text an input method is composing (underlined until it is committed).
    marked: Option<Range<usize>>,
    history: History,
}

impl EditBuffer {
    pub(super) fn text(&self) -> &str {
        &self.text
    }

    /// The selected bytes (empty at the caret). Every offset of the buffer counts bytes of its text.
    pub(super) fn selected(&self) -> Range<usize> {
        self.selection.range()
    }

    pub(super) fn has_selection(&self) -> bool {
        !self.selection.is_empty()
    }

    /// The caret is at the start of the selection.
    pub(super) fn reversed(&self) -> bool {
        self.selection.reversed()
    }

    pub(super) fn caret(&self) -> usize {
        self.selection.caret()
    }

    pub(super) fn marked(&self) -> Option<&Range<usize>> {
        self.marked.as_ref()
    }

    /// The input method committed or dropped its composition.
    pub(super) fn unmark(&mut self) {
        self.marked = None;
    }

    /// Replaces the text with nothing to undo; the caret goes to the end.
    pub(super) fn set_text(&mut self, text: String) {
        self.history.clear();
        self.text = text;
        self.selection.collapse(self.text.len());
        self.marked = None;
    }

    /// Selects `range` (byte offsets, clamped to character boundaries).
    pub(super) fn select(&mut self, range: Range<usize>) {
        self.selection
            .set(self.char_floor(range.start)..self.char_floor(range.end));
    }

    /// The caret to `offset`; ends the undo step in progress.
    pub(super) fn move_to(&mut self, offset: usize) {
        self.history.end_step();
        self.selection.collapse(offset);
    }

    /// Extends the selection to `offset`; ends the undo step in progress.
    pub(super) fn select_to(&mut self, offset: usize) {
        self.history.end_step();
        self.selection.extend(offset);
    }

    /// The caret to `offset` ([`Self::move_to`]), or the selection extended to it ([`Self::select_to`]).
    pub(super) fn caret_to(&mut self, offset: usize, how: CaretMove) {
        match how {
            CaretMove::Move => self.move_to(offset),
            CaretMove::Extend => self.select_to(offset),
        }
    }

    /// `i` clamped to the text and moved back to the start of the character it falls into.
    pub(super) fn char_floor(&self, i: usize) -> usize {
        let mut i = i.min(self.text.len());
        while !self.text.is_char_boundary(i) {
            i -= 1;
        }
        i
    }

    pub(super) fn previous_boundary(&self, offset: usize) -> usize {
        self.text
            .grapheme_indices(true)
            .rev()
            .find_map(|(i, _)| (i < offset).then_some(i))
            .unwrap_or(0)
    }

    pub(super) fn next_boundary(&self, offset: usize) -> usize {
        self.text
            .grapheme_indices(true)
            .find_map(|(i, _)| (i > offset).then_some(i))
            .unwrap_or(self.text.len())
    }

    /// Start of the word before `offset` (Ctrl+Left, Ctrl+Backspace).
    pub(super) fn word_start(&self, offset: usize) -> usize {
        let before = &self.text[..offset];
        let trimmed = before.trim_end_matches(|c: char| !c.is_alphanumeric());
        trimmed
            .rfind(|c: char| !c.is_alphanumeric())
            .map_or(0, |i| {
                i + trimmed[i..].chars().next().map_or(1, char::len_utf8)
            })
    }

    /// End of the word after `offset` (Ctrl+Right, Ctrl+Delete).
    pub(super) fn word_end(&self, offset: usize) -> usize {
        let after = &self.text[offset..];
        let skip = after.len()
            - after
                .trim_start_matches(|c: char| !c.is_alphanumeric())
                .len();
        let rest = &after[skip..];
        offset
            + skip
            + rest
                .find(|c: char| !c.is_alphanumeric())
                .unwrap_or(rest.len())
    }

    /// The text and selection now (for the history).
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            text: self.text.clone(),
            selected: self.selection.range(),
        }
    }

    /// Replaces `range` with `text` as a change the user can undo.
    pub(super) fn edit(&mut self, kind: Edit, range: Range<usize>, text: &str) {
        self.history.before(kind, self.snapshot(), text);
        self.replace(range, text);
    }

    /// Replaces `range` with `text`, the caret after it; no undo step of its own (a composition was a step since it
    /// began).
    pub(super) fn replace(&mut self, range: Range<usize>, text: &str) {
        self.text.replace_range(range.clone(), text);
        self.selection.collapse(range.start + text.len());
        self.marked = None;
    }

    /// Deletes the selection, or without one the text between the caret and `offset`; false when nothing was
    /// deleted.
    pub(super) fn delete_to(&mut self, offset: usize, kind: Edit) -> bool {
        let range = if self.selection.is_empty() {
            let c = self.caret();
            if offset < c { offset..c } else { c..offset }
        } else {
            self.selection.range()
        };
        if range.is_empty() {
            return false;
        }
        self.edit(kind, range, "");
        true
    }

    /// Ctrl+Z (undo: back to the state before the last step) or Ctrl+Y, Ctrl+Shift+Z (redo: forward again); false
    /// when there was none.
    pub(super) fn undo(&mut self, step: UndoStep) -> bool {
        let current = self.snapshot();
        let target = match step {
            UndoStep::Undo => self.history.undo(current),
            UndoStep::Redo => self.history.redo(current),
        };
        let Some(Snapshot { text, selected }) = target else {
            return false;
        };
        self.text = text;
        self.selection.set(selected);
        self.marked = None;
        true
    }

    /// Whether [`Self::undo`] with `step` would change the field.
    pub(super) fn can_undo(&self, step: UndoStep) -> bool {
        self.history.can(step)
    }

    /// An input method puts `text` in place of `range` and keeps composing it; `caret`: its caret as bytes of `text`
    /// (`None`: after it).
    pub(super) fn compose(&mut self, range: Range<usize>, text: &str, caret: Option<Range<usize>>) {
        if self.marked.is_none() && !text.is_empty() {
            self.history.before(Edit::Typing, self.snapshot(), text);
        }
        self.text.replace_range(range.clone(), text);
        self.marked = (!text.is_empty()).then(|| range.start..range.start + text.len());
        // The input method's caret counts in the composition (`text`), not in the whole field.
        let caret = caret.unwrap_or(text.len()..text.len());
        self.selection
            .place(caret.start + range.start..caret.end + range.start);
    }
}

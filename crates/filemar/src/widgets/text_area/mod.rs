//! A multi-line text editor (a file's tab, `crate::viewer`): the text in the monospace font, a caret and a
//! selection, typing through the platform's input handler (IME, dead keys), the keyboard and mouse of a text editor,
//! the clipboard, undo and redo, scrolling in both directions. Read-only until [`TextArea::set_read_only`] allows
//! editing; read-only it still selects and copies. Only the lines in view are shaped and painted, so a long file
//! costs no more per frame than a short one.
//!
//! Keys and mouse are in [`keys`], painting in [`element`], the input handler in [`input`], undo in [`history`], the
//! line index in [`lines`].

mod element;
mod history;
mod input;
mod keys;
mod lines;

use gpui::{App, Context, EventEmitter, FocusHandle, Focusable, Pixels, Point, Window};
use history::{Change, Edit, History};
use lines::Lines;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation as _;

/// What the editor tells its owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AreaEvent {
    /// The text changed (typing, paste, undo …).
    Changed,
}

pub struct TextArea {
    focus: FocusHandle,
    text: String,
    lines: Lines,
    /// The selection as byte offsets; empty: the caret. `reversed`: the caret is at its start.
    selected: Range<usize>,
    reversed: bool,
    /// The IME's composition.
    marked: Option<Range<usize>>,
    /// While composing: the text the composition replaced and the selection before it (for the undo step).
    composing: Option<(String, Range<usize>)>,
    read_only: bool,
    history: History,
    /// Counts the changes; the owner compares it with the count at the last save.
    version: u64,
    /// How far the text is scrolled (both ≥ 0).
    scroll: Point<Pixels>,
    /// Where the caret goes when moving up and down (x in the line), kept across short lines.
    goal_x: Option<Pixels>,
    /// The left button is down in the text: moving selects.
    selecting: bool,
    /// The scroll bar's thumb is being dragged: the pointer's offset from the thumb's top.
    thumb_drag: Option<Pixels>,
    /// Scroll so the caret is in view at the next paint.
    reveal: bool,
    /// Geometry of the last paint (`element.rs`): where the text is, line height, the shaped lines in view.
    layout: Option<element::Layout>,
    /// Tab moves the keyboard focus on (a field in a dialog) instead of typing a tab.
    pub tab_moves_focus: bool,
}

impl EventEmitter<AreaEvent> for TextArea {}

impl Focusable for TextArea {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TextArea {
    pub fn new(text: String, cx: &mut Context<Self>) -> Self {
        let lines = Lines::new(&text);
        TextArea {
            focus: cx.focus_handle().tab_stop(true),
            text,
            lines,
            selected: 0..0,
            reversed: false,
            marked: None,
            composing: None,
            read_only: true,
            history: History::default(),
            version: 0,
            scroll: Point::default(),
            goal_x: None,
            selecting: false,
            thumb_drag: None,
            reveal: false,
            layout: None,
            tab_moves_focus: false,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Replaces the whole text (a reload): nothing to undo; the caret stays where it was as far as possible.
    pub fn set_text(&mut self, text: String, cx: &mut Context<Self>) {
        self.lines = Lines::new(&text);
        self.text = text;
        let c = self.fix(self.cursor());
        (self.selected, self.reversed, self.marked, self.composing) = (c..c, false, None, None);
        self.history.clear();
        self.version += 1;
        cx.notify();
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn set_read_only(&mut self, read_only: bool, cx: &mut Context<Self>) {
        self.read_only = read_only;
        (self.marked, self.composing) = (None, None);
        self.history.end_step();
        cx.notify();
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus, cx);
    }

    /// Line and column of the caret, from 1 (the column counts characters).
    pub fn caret_position(&self) -> (usize, usize) {
        let c = self.cursor();
        let line = self.lines.line_of(c);
        let start = self.lines.range(line, self.text.len()).start;
        (line + 1, self.text[start..c].chars().count() + 1)
    }

    fn cursor(&self) -> usize {
        if self.reversed { self.selected.start } else { self.selected.end }
    }

    /// `offset` moved back to a character boundary inside the text.
    fn fix(&self, offset: usize) -> usize {
        let mut i = offset.min(self.text.len());
        while !self.text.is_char_boundary(i) {
            i -= 1;
        }
        i
    }

    fn line_range(&self, line: usize) -> Range<usize> {
        self.lines.range(line, self.text.len())
    }

    fn move_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.history.end_step();
        (self.selected, self.reversed, self.reveal) = (offset..offset, false, true);
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.history.end_step();
        if self.reversed {
            self.selected.start = offset;
        } else {
            self.selected.end = offset;
        }
        if self.selected.end < self.selected.start {
            self.reversed = !self.reversed;
            self.selected = self.selected.end..self.selected.start;
        }
        self.reveal = true;
        cx.notify();
    }

    fn select_all(&mut self, cx: &mut Context<Self>) {
        (self.selected, self.reversed) = (0..self.text.len(), false);
        cx.notify();
    }

    /// The grapheme boundary before `offset`, within its line's neighborhood (never scans the whole text).
    fn previous_boundary(&self, offset: usize) -> usize {
        let from = self.line_range(self.lines.line_of(offset.saturating_sub(1))).start;
        self.text[from..offset].grapheme_indices(true).next_back().map_or(offset.saturating_sub(1), |(i, _)| from + i)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        let to = self.line_range(self.lines.line_of(offset)).end;
        if offset >= to {
            // At a line's end: past the line break.
            return (offset + 1).min(self.text.len());
        }
        self.text[offset..to].grapheme_indices(true).nth(1).map_or(to, |(i, _)| offset + i)
    }

    /// Start of the word before `offset` (Ctrl+Left, Ctrl+Backspace); stops at the line's start.
    fn word_start(&self, offset: usize) -> usize {
        let start = self.line_range(self.lines.line_of(offset)).start;
        if offset == start {
            return offset.saturating_sub(1);
        }
        let before = &self.text[start..offset];
        let trimmed = before.trim_end_matches(|c: char| !c.is_alphanumeric());
        start
            + trimmed
                .rfind(|c: char| !c.is_alphanumeric())
                .map_or(0, |i| i + trimmed[i..].chars().next().map_or(1, char::len_utf8))
    }

    /// End of the word after `offset` (Ctrl+Right, Ctrl+Delete); stops at the line's end.
    fn word_end(&self, offset: usize) -> usize {
        let end = self.line_range(self.lines.line_of(offset)).end;
        if offset >= end {
            return (offset + 1).min(self.text.len());
        }
        let after = &self.text[offset..end];
        let skip = after.len() - after.trim_start_matches(|c: char| !c.is_alphanumeric()).len();
        let rest = &after[skip..];
        offset + skip + rest.find(|c: char| !c.is_alphanumeric()).unwrap_or(rest.len())
    }

    /// Replaces `range` with `text` as a change the user can undo (nothing while read-only).
    fn edit(&mut self, kind: Edit, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        if self.read_only {
            return;
        }
        let end = range.start + text.len();
        let change = Change {
            at: range.start,
            removed: self.text[range.clone()].to_owned(),
            inserted: text.to_owned(),
            before: self.selected.clone(),
            after: end..end,
        };
        self.history.record(kind, change);
        self.replace(range, text, cx);
    }

    /// Replaces `range` with `text` and puts the caret after it.
    fn replace(&mut self, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        self.text.replace_range(range.clone(), text);
        self.lines.replaced(range.clone(), text, self.text.len());
        let end = range.start + text.len();
        (self.selected, self.reversed, self.marked, self.goal_x) = (end..end, false, None, None);
        self.composing = None;
        self.changed(cx);
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.version += 1;
        self.reveal = true;
        cx.emit(AreaEvent::Changed);
        cx.notify();
    }

    /// Ctrl+Z (`redo`: Ctrl+Y, Ctrl+Shift+Z).
    fn undo(&mut self, redo: bool, cx: &mut Context<Self>) {
        if self.read_only {
            return;
        }
        let step = if redo { self.history.redo() } else { self.history.undo() };
        let Some(step) = step else { return };
        let (old, new, selection) = match redo {
            false => (&step.inserted, &step.removed, step.before.clone()),
            true => (&step.removed, &step.inserted, step.after.clone()),
        };
        let range = step.at..step.at + old.len();
        self.text.replace_range(range.clone(), new);
        self.lines.replaced(range, new, self.text.len());
        (self.selected, self.reversed, self.marked) = (self.fix(selection.start)..self.fix(selection.end), false, None);
        self.changed(cx);
    }

    /// Deletes the selection, or without one the text between the caret and `offset`.
    fn delete_to(&mut self, offset: usize, kind: Edit, cx: &mut Context<Self>) {
        let range = if self.selected.is_empty() {
            let c = self.cursor();
            if offset < c { offset..c } else { c..offset }
        } else {
            self.selected.clone()
        };
        if !range.is_empty() {
            self.edit(kind, range, "", cx);
        }
    }
}

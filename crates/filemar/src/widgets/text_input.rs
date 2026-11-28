//! A text field (address bar, search box, rename, dialogs, palette), one line or several
//! ([`super::text_area`]): typing through the platform's input
//! handler (IME, dead keys), selection by mouse and keyboard, clipboard, word moves (Ctrl+Left / Right), undo and
//! redo ([`super::text_history`]). Editing keys are handled here and stop propagating; Alt+Left / Right are left to
//! the window (Back / Forward, as in Explorer's address bar); Enter and Esc are reported as [`InputEvent`]s to the
//! owner. Painting is in [`super::text_element`].

use super::text_history::{Edit, History, Snapshot};
use crate::commands::key::Key;
use gpui::{
    App, Bounds, ClipboardItem, Context, EventEmitter, FocusHandle, Focusable, KeyDownEvent, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ShapedLine, SharedString, Window,
};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation as _;

/// What the field tells its owner.
#[derive(Clone, Debug)]
pub enum InputEvent {
    /// The text changed (every keystroke).
    Changed,
    /// Enter.
    Submit,
    /// Esc.
    Cancel,
    /// The field lost the keyboard focus.
    Blur,
    /// Up / Down / Page Up / Page Down / Tab ("tab", "shift-tab") while the field has the focus, with
    /// `forward_keys` (lists under a field: palette, suggestions); "paste" with `owner_pastes`.
    Key(&'static str),
}

pub struct TextInput {
    pub(super) focus: FocusHandle,
    pub(super) content: String,
    pub(super) placeholder: SharedString,
    pub(super) selected: Range<usize>,
    pub(super) reversed: bool,
    pub(super) marked: Option<Range<usize>>,
    pub(super) last_layout: Option<ShapedLine>,
    pub(super) last_bounds: Option<Bounds<Pixels>>,
    /// How far the line is moved to the left so the caret stays inside the field (set while painting).
    pub(super) scroll_x: Pixels,
    selecting: bool,
    /// Had the focus in the last frame (a field reached by Tab scrolls into view once).
    pub(super) was_focused: bool,
    /// Undo and redo.
    pub(super) history: History,
    /// Report Up/Down/Tab instead of ignoring them.
    pub forward_keys: bool,
    /// A password: shown as stars, never copied.
    pub masked: bool,
    /// Ctrl+V / Shift+Insert are reported as `InputEvent::Key("paste")` and the owner inserts the text
    /// ([`TextInput::insert_pasted`]), e.g. the address bar cleaning up a pasted path.
    pub owner_pastes: bool,
    /// Several lines ([`TextInput::multiline`]).
    pub(super) area: Option<super::text_area::Area>,
    /// A file or folder name being renamed ([`TextInput::set_name`]): whether it is a folder (no extension).
    name_is_dir: Option<bool>,
}

/// Ctrl for select all / copy / cut / paste: not together with Alt, which is AltGr on Windows.
fn ctrl_only(m: Modifiers) -> bool {
    m.control && !m.alt
}

impl EventEmitter<InputEvent> for TextInput {}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TextInput {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        // A Tab stop: dialogs move through their fields and controls with Tab (`focus::dialog_keys`).
        let focus = cx.focus_handle().tab_stop(true);
        cx.on_blur(&focus, window, |_, _, cx| cx.emit(InputEvent::Blur)).detach();
        TextInput {
            focus,
            content: String::new(),
            placeholder: SharedString::default(),
            selected: 0..0,
            reversed: false,
            marked: None,
            last_layout: None,
            last_bounds: None,
            scroll_x: Pixels::ZERO,
            selecting: false,
            was_focused: false,
            history: History::default(),
            forward_keys: false,
            masked: false,
            owner_pastes: false,
            area: None,
            name_is_dir: None,
        }
    }

    pub fn with_placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
        self
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    pub fn set_placeholder(&mut self, text: impl Into<SharedString>) {
        self.placeholder = text.into();
    }

    /// Replaces the text; the caret goes to the end. Emits no [`InputEvent::Changed`].
    pub fn set_text(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.history.clear();
        self.content = text.into();
        self.selected = self.content.len()..self.content.len();
        self.reversed = false;
        self.marked = None;
        cx.notify();
    }

    /// Selects `range` (byte offsets, clamped to character boundaries), e.g. the name without the extension.
    pub fn select(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        self.selected = self.char_floor(range.start)..self.char_floor(range.end);
        self.reversed = false;
        cx.notify();
    }

    /// A file or folder name to rename: sets it and selects the name without its extension; further
    /// [`Self::next_name_part`] calls (F2) cycle the selection (`naming::rename_selection`).
    pub fn set_name(&mut self, name: impl Into<String>, is_dir: bool, cx: &mut Context<Self>) {
        self.set_text(name, cx);
        self.name_is_dir = Some(is_dir);
        let range = filemar_core::naming::rename_selection(&self.content, is_dir, None);
        self.select(range, cx);
    }

    /// F2 while a name set by [`Self::set_name`] is edited: selects the next part of the name, the typed text
    /// stays. Nothing for other fields.
    pub fn next_name_part(&mut self, cx: &mut Context<Self>) {
        let Some(is_dir) = self.name_is_dir else { return };
        let range = filemar_core::naming::rename_selection(&self.content, is_dir, Some(self.selected.clone()));
        self.select(range, cx);
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.select(0..self.content.len(), cx);
    }

    /// The selected bytes (empty at the caret).
    pub fn selection(&self) -> Range<usize> {
        self.selected.clone()
    }

    /// Puts `text` in place of `range` (byte offsets, clamped to character boundaries) as one undo step, the caret
    /// after it; for owners that paste themselves (`owner_pastes`).
    pub fn insert_pasted(&mut self, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        let range = self.char_floor(range.start)..self.char_floor(range.end.max(range.start));
        self.edit(Edit::Other, range, text, cx);
    }

    /// Gives `input` the keyboard focus.
    pub fn focus(input: &gpui::Entity<TextInput>, window: &mut Window, cx: &mut App) {
        let focus = input.read(cx).focus.clone();
        window.focus(&focus, cx);
    }

    pub fn is_focused(&self, window: &Window) -> bool {
        self.focus.is_focused(window)
    }

    pub(super) fn cursor(&self) -> usize {
        if self.reversed { self.selected.start } else { self.selected.end }
    }

    pub(super) fn move_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.history.end_step();
        self.forget_goal();
        self.selected = offset..offset;
        self.reversed = false;
        cx.notify();
    }

    pub(super) fn select_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.history.end_step();
        self.forget_goal();
        if self.reversed {
            self.selected.start = offset;
        } else {
            self.selected.end = offset;
        }
        if self.selected.end < self.selected.start {
            self.reversed = !self.reversed;
            self.selected = self.selected.end..self.selected.start;
        }
        cx.notify();
    }

    /// The caret moved or the text changed: Up / Down in a multi-line field aim at the new column.
    fn forget_goal(&mut self) {
        if let Some(area) = self.area.as_mut() {
            area.goal_x = None;
        }
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        self.content.grapheme_indices(true).rev().find_map(|(i, _)| (i < offset).then_some(i)).unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.content.grapheme_indices(true).find_map(|(i, _)| (i > offset).then_some(i)).unwrap_or(self.content.len())
    }

    /// Start of the word before `offset` (Ctrl+Left, Ctrl+Backspace).
    fn word_start(&self, offset: usize) -> usize {
        let before = &self.content[..offset];
        let trimmed = before.trim_end_matches(|c: char| !c.is_alphanumeric());
        trimmed
            .rfind(|c: char| !c.is_alphanumeric())
            .map_or(0, |i| i + trimmed[i..].chars().next().map_or(1, char::len_utf8))
    }

    /// End of the word after `offset` (Ctrl+Right, Ctrl+Delete).
    fn word_end(&self, offset: usize) -> usize {
        let after = &self.content[offset..];
        let skip = after.len() - after.trim_start_matches(|c: char| !c.is_alphanumeric()).len();
        let rest = &after[skip..];
        offset + skip + rest.find(|c: char| !c.is_alphanumeric()).unwrap_or(rest.len())
    }

    /// The text and selection now (for the history).
    pub(super) fn snapshot(&self) -> Snapshot {
        Snapshot { text: self.content.clone(), selected: self.selected.clone() }
    }

    /// Replaces `range` with `text` as a change the user can undo.
    pub(super) fn edit(&mut self, kind: Edit, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        self.history.before(kind, self.snapshot(), text);
        self.replace(range, text, cx);
    }

    /// Ctrl+Z (`redo`: Ctrl+Y, Ctrl+Shift+Z): back to the state before the last step, or forward again.
    fn undo(&mut self, redo: bool, cx: &mut Context<Self>) {
        let current = self.snapshot();
        let target = if redo { self.history.redo(current) } else { self.history.undo(current) };
        if let Some(Snapshot { text, selected }) = target {
            self.content = text;
            self.selected = selected;
            self.reversed = false;
            self.marked = None;
            cx.emit(InputEvent::Changed);
            cx.notify();
        }
    }

    pub(super) fn replace(&mut self, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        self.content.replace_range(range.clone(), text);
        let end = range.start + text.len();
        self.selected = end..end;
        self.reversed = false;
        self.marked = None;
        self.forget_goal();
        cx.emit(InputEvent::Changed);
        cx.notify();
    }

    /// Deletes the selection, or without one the text between the caret and `offset`.
    fn delete_to(&mut self, offset: usize, kind: Edit, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            let c = self.cursor();
            let range = if offset < c { offset..c } else { c..offset };
            if range.is_empty() {
                return;
            }
            self.edit(kind, range, "", cx);
        } else {
            self.edit(kind, self.selected.clone(), "", cx);
        }
    }

    pub(super) fn key_down(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // A key that types a character with its modifiers (AltGr, a dead key): the text comes through the input
        // handler. AltGr arrives as Ctrl+Alt on Windows – AltGr+A / C / X / V are letters on several layouts.
        if e.prefer_character_input {
            return;
        }
        let m = e.keystroke.modifiers;
        let key = Key::of(&e.keystroke);
        // Alt+Left / Right are Back / Forward of the window, also from a text field.
        if m.alt && !m.control && matches!(key, Some(Key::ArrowLeft | Key::ArrowRight)) {
            return;
        }
        if self.area_key(e, window, cx) {
            cx.stop_propagation();
            return;
        }
        let word = m.control;
        let ctrl = ctrl_only(m);
        let c = self.cursor();
        match key {
            Some(Key::ArrowLeft) => {
                let to = if word { self.word_start(c) } else { self.previous_boundary(c) };
                let to = if !m.shift && !word && !self.selected.is_empty() { self.selected.start } else { to };
                if m.shift { self.select_to(to, cx) } else { self.move_to(to, cx) }
            }
            Some(Key::ArrowRight) => {
                let to = if word { self.word_end(c) } else { self.next_boundary(c) };
                let to = if !m.shift && !word && !self.selected.is_empty() { self.selected.end } else { to };
                if m.shift { self.select_to(to, cx) } else { self.move_to(to, cx) }
            }
            Some(Key::Home) => {
                if m.shift {
                    self.select_to(0, cx)
                } else {
                    self.move_to(0, cx)
                }
            }
            Some(Key::End) => {
                let end = self.content.len();
                if m.shift { self.select_to(end, cx) } else { self.move_to(end, cx) }
            }
            Some(Key::Backspace) => {
                let to = if word { self.word_start(c) } else { self.previous_boundary(c) };
                self.delete_to(to, Edit::Deleting, cx)
            }
            Some(Key::Delete) => {
                self.delete_to(if word { self.word_end(c) } else { self.next_boundary(c) }, Edit::Deleting, cx)
            }
            Some(Key::A) if ctrl => self.select_all(cx),
            Some(Key::C | Key::Insert) if ctrl => self.copy(cx),
            // A masked field is not copied, so it is not cut either (the text would be lost).
            Some(Key::X) if ctrl && !self.masked => {
                self.copy(cx);
                self.delete_to(c, Edit::Other, cx);
            }
            Some(Key::Z) if ctrl => self.undo(m.shift, cx),
            Some(Key::Y) if ctrl => self.undo(true, cx),
            Some(Key::V) if ctrl => self.paste(cx),
            Some(Key::Insert) if m.shift => self.paste(cx),
            Some(Key::Enter) => cx.emit(InputEvent::Submit),
            Some(Key::Escape) => cx.emit(InputEvent::Cancel),
            // Tab with Ctrl or Alt is not the field's: Ctrl+Tab goes on to the window (next tab).
            Some(Key::Tab) if m.control || m.alt || m.platform => return,
            Some(key @ (Key::ArrowUp | Key::ArrowDown | Key::Tab | Key::PageUp | Key::PageDown))
                if self.forward_keys =>
            {
                cx.emit(InputEvent::Key(match key {
                    Key::ArrowUp => "up",
                    Key::ArrowDown => "down",
                    Key::Tab if m.shift => "shift-tab",
                    Key::Tab => "tab",
                    Key::PageUp => "pageup",
                    _ => "pagedown",
                }));
            }
            // Everything else: typed text arrives through the input handler; commands bubble up.
            _ => return,
        }
        cx.stop_propagation();
    }

    fn copy(&self, cx: &mut Context<Self>) {
        if !self.selected.is_empty() && !self.masked {
            cx.write_to_clipboard(ClipboardItem::new_string(self.content[self.selected.clone()].to_owned()));
        }
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        if self.owner_pastes {
            cx.emit(InputEvent::Key("paste"));
            return;
        }
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let line = match self.area {
                Some(_) => text.replace("\r\n", "\n").replace('\r', "\n"),
                None => text.replace(['\r', '\n'], " "),
            };
            self.edit(Edit::Other, self.selected.clone(), &line, cx);
        }
    }

    fn index_at(&self, position: Point<Pixels>, window: &Window) -> usize {
        if self.area.is_some() {
            return self.area_index_at(position, window);
        }
        let (Some(bounds), Some(line)) = (self.last_bounds.as_ref(), self.last_layout.as_ref()) else { return 0 };
        if self.content.is_empty() || position.y < bounds.top() {
            return 0;
        }
        if position.y > bounds.bottom() {
            return self.content.len();
        }
        // A masked field shows one star per byte: a position between the stars of one character is moved to its start.
        self.char_floor(line.closest_index_for_x(position.x - bounds.left() + self.scroll_x))
    }

    /// `i` clamped to the text and moved back to the start of the character it falls into.
    pub(super) fn char_floor(&self, i: usize) -> usize {
        let mut i = i.min(self.content.len());
        while !self.content.is_char_boundary(i) {
            i -= 1;
        }
        i
    }

    pub(super) fn mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let at = self.index_at(e.position, window);
        if e.click_count >= 2 {
            let start = self.word_start(self.next_boundary(at).min(self.content.len()));
            let end = self.word_end(start);
            self.select(start..end, cx);
            return;
        }
        self.selecting = true;
        if e.modifiers.shift { self.select_to(at, cx) } else { self.move_to(at, cx) }
    }

    pub(super) fn mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.selecting = false;
    }

    pub(super) fn mouse_move(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.selecting && e.pressed_button == Some(MouseButton::Left) {
            self.select_to(self.index_at(e.position, window), cx);
        }
    }

    pub(super) fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8 = 0;
        let mut utf16 = 0;
        for ch in self.content.chars() {
            if utf16 >= offset {
                break;
            }
            utf16 += ch.len_utf16();
            utf8 += ch.len_utf8();
        }
        utf8
    }

    pub(super) fn offset_to_utf16(&self, offset: usize) -> usize {
        self.content[..offset.min(self.content.len())].chars().map(char::len_utf16).sum()
    }

    pub(super) fn range_to_utf16(&self, r: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(r.start)..self.offset_to_utf16(r.end)
    }

    pub(super) fn range_from_utf16(&self, r: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(r.start)..self.offset_from_utf16(r.end)
    }
}

/// `range` in UTF-16 units of `text` as byte offsets into `text` (an IME's caret inside its composition).
pub(super) fn utf16_range_in(text: &str, range: &Range<usize>) -> Range<usize> {
    let byte = |offset: usize| {
        let mut utf16 = 0;
        for (i, ch) in text.char_indices() {
            if utf16 >= offset {
                return i;
            }
            utf16 += ch.len_utf16();
        }
        text.len()
    };
    byte(range.start)..byte(range.end)
}

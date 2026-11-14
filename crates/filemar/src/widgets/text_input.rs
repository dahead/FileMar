//! A one-line text field (address bar, search box, rename, dialogs, palette): typing through the platform's input
//! handler (IME, dead keys), selection by mouse and keyboard, clipboard, word moves (Ctrl+Left / Right), undo and
//! redo ([`super::text_history`]). Editing keys are handled here and stop propagating; Alt+Left / Right are left to
//! the window (Back / Forward, as in Explorer's address bar); Enter and Esc are reported as [`InputEvent`]s to the
//! owner. Painting is in [`super::text_element`].

use super::text_history::{Edit, History, Snapshot};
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
    /// Up / Down / Tab while the field has the focus (lists under a field: palette, suggestions).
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
    /// Shown as stars, never copied.
    pub masked: bool,
    /// A password ([`TextInput::make_secret`]): no undo history, never copied (also while shown), overwritten when
    /// replaced and when the field goes.
    pub(super) secret: bool,
}

/// Room reserved in a password field, so typing does not move it (a move would leave the old bytes behind).
const SECRET_CAPACITY: usize = 256;

/// Ctrl for select all / copy / cut / paste: not together with Alt, which is AltGr on Windows.
fn ctrl_only(m: Modifiers) -> bool {
    m.control && !m.alt
}

impl EventEmitter<InputEvent> for TextInput {}

impl Drop for TextInput {
    fn drop(&mut self) {
        if self.secret {
            filemar_core::secret::wipe(&mut self.content);
        }
    }
}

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
            secret: false,
        }
    }

    /// Turns the field into a password field: masked, no undo history, never copied, overwritten when replaced and
    /// dropped.
    pub fn make_secret(&mut self) {
        self.secret = true;
        self.masked = true;
        self.history.clear();
        self.content.reserve(SECRET_CAPACITY);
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
        let mut text = text.into();
        if self.secret {
            // Into the reserved buffer; the old text and the handed-over one are overwritten.
            filemar_core::secret::wipe(&mut self.content);
            self.content.push_str(&text);
            filemar_core::secret::wipe(&mut text);
        } else {
            self.content = text;
        }
        self.selected = self.content.len()..self.content.len();
        self.reversed = false;
        self.marked = None;
        cx.notify();
    }

    /// Selects `range` (byte offsets, clamped to character boundaries), e.g. the name without the extension.
    pub fn select(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        let fix = |i: usize| {
            let mut i = i.min(self.content.len());
            while !self.content.is_char_boundary(i) {
                i -= 1;
            }
            i
        };
        self.selected = fix(range.start)..fix(range.end);
        self.reversed = false;
        cx.notify();
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.select(0..self.content.len(), cx);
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

    fn move_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.history.end_step();
        self.selected = offset..offset;
        self.reversed = false;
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
        cx.notify();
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

    /// Replaces the selection with `text` and reports the change.
    /// The text and selection now (for the history).
    pub(super) fn snapshot(&self) -> Snapshot {
        Snapshot { text: self.content.clone(), selected: self.selected.clone() }
    }

    /// Replaces `range` with `text` as a change the user can undo.
    pub(super) fn edit(&mut self, kind: Edit, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        if !self.secret {
            self.history.before(kind, self.snapshot(), text);
        }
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

    pub(super) fn key_down(&mut self, e: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        // A key that types a character with its modifiers (AltGr, a dead key): the text comes through the input
        // handler. AltGr arrives as Ctrl+Alt on Windows – AltGr+A / C / X / V are letters on several layouts.
        if e.prefer_character_input {
            return;
        }
        let m = e.keystroke.modifiers;
        let key = e.keystroke.key.as_str();
        // Alt+Left / Right are Back / Forward of the window, also from a text field.
        if m.alt && !m.control && matches!(key, "left" | "right") {
            return;
        }
        let word = m.control;
        let ctrl = ctrl_only(m);
        let c = self.cursor();
        match key {
            "left" => {
                let to = if word { self.word_start(c) } else { self.previous_boundary(c) };
                let to = if !m.shift && !word && !self.selected.is_empty() { self.selected.start } else { to };
                if m.shift { self.select_to(to, cx) } else { self.move_to(to, cx) }
            }
            "right" => {
                let to = if word { self.word_end(c) } else { self.next_boundary(c) };
                let to = if !m.shift && !word && !self.selected.is_empty() { self.selected.end } else { to };
                if m.shift { self.select_to(to, cx) } else { self.move_to(to, cx) }
            }
            "home" => {
                if m.shift {
                    self.select_to(0, cx)
                } else {
                    self.move_to(0, cx)
                }
            }
            "end" => {
                let end = self.content.len();
                if m.shift { self.select_to(end, cx) } else { self.move_to(end, cx) }
            }
            "backspace" => {
                let to = if word { self.word_start(c) } else { self.previous_boundary(c) };
                self.delete_to(to, Edit::Deleting, cx)
            }
            "delete" => self.delete_to(if word { self.word_end(c) } else { self.next_boundary(c) }, Edit::Deleting, cx),
            "a" if ctrl => self.select_all(cx),
            "c" | "insert" if ctrl => self.copy(cx),
            "x" if ctrl => {
                self.copy(cx);
                self.delete_to(c, Edit::Other, cx);
            }
            "z" if ctrl => self.undo(m.shift, cx),
            "y" if ctrl => self.undo(true, cx),
            "v" if ctrl => self.paste(cx),
            "insert" if m.shift => self.paste(cx),
            "enter" => cx.emit(InputEvent::Submit),
            "escape" => cx.emit(InputEvent::Cancel),
            key @ ("up" | "down" | "tab" | "pageup" | "pagedown") if self.forward_keys => {
                cx.emit(InputEvent::Key(match key {
                    "up" => "up",
                    "down" => "down",
                    "tab" => "tab",
                    "pageup" => "pageup",
                    _ => "pagedown",
                }));
            }
            // Everything else: typed text arrives through the input handler; commands bubble up.
            _ => return,
        }
        cx.stop_propagation();
    }

    fn copy(&self, cx: &mut Context<Self>) {
        if !self.selected.is_empty() && !self.masked && !self.secret {
            cx.write_to_clipboard(ClipboardItem::new_string(self.content[self.selected.clone()].to_owned()));
        }
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let line = text.replace(['\r', '\n'], " ");
            self.edit(Edit::Other, self.selected.clone(), &line, cx);
        }
    }

    fn index_at(&self, position: Point<Pixels>) -> usize {
        let (Some(bounds), Some(line)) = (self.last_bounds.as_ref(), self.last_layout.as_ref()) else { return 0 };
        if self.content.is_empty() || position.y < bounds.top() {
            return 0;
        }
        if position.y > bounds.bottom() {
            return self.content.len();
        }
        line.closest_index_for_x(position.x - bounds.left() + self.scroll_x)
    }

    pub(super) fn mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let at = self.index_at(e.position);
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

    pub(super) fn mouse_move(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.selecting && e.pressed_button == Some(MouseButton::Left) {
            self.select_to(self.index_at(e.position), cx);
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

#[cfg(test)]
mod tests {
    use super::{ctrl_only, utf16_range_in};
    use gpui::Modifiers;

    #[test]
    fn an_ime_caret_is_counted_in_its_composition() {
        // "日本" is two UTF-16 units and six bytes: the caret after both is at byte 6 of the composition.
        assert_eq!(utf16_range_in("日本", &(2..2)), 6..6);
        assert_eq!(utf16_range_in("日本", &(1..2)), 3..6);
        // A character outside the basic plane is two UTF-16 units and four bytes.
        assert_eq!(utf16_range_in("a😀b", &(3..4)), 5..6);
        // Past the end: the end.
        assert_eq!(utf16_range_in("ab", &(5..9)), 2..2);
    }

    #[test]
    fn altgr_is_not_ctrl() {
        assert!(ctrl_only(Modifiers { control: true, ..Default::default() }));
        assert!(ctrl_only(Modifiers { control: true, shift: true, ..Default::default() }));
        // AltGr on Windows.
        assert!(!ctrl_only(Modifiers { control: true, alt: true, ..Default::default() }));
        assert!(!ctrl_only(Modifiers { alt: true, ..Default::default() }));
    }
}

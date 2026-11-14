//! Keyboard and pointer of a [`TextArea`]: the keys of a text editor (arrows by character, word, line and page,
//! Home / End, Ctrl+Home / End, Backspace / Delete by character or word, Enter, Tab, select all, the clipboard, undo
//! and redo), clicking, double-clicking a word, triple-clicking a line, selecting by dragging, the wheel and the
//! scroll bar's thumb. Editing keys are handled here and stop propagating; the rest bubbles up to the window's
//! commands (Ctrl+S, Ctrl+W, F5 …).

use super::TextArea;
use super::element::{AreaElement, BAR};
use super::history::Edit;
use gpui::{
    ClipboardItem, Context, CursorStyle, InteractiveElement as _, IntoElement, KeyDownEvent, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Render, ScrollWheelEvent,
    Styled as _, Window, div, px,
};

/// Ctrl for select all / copy / cut / paste: not together with Alt, which is AltGr on Windows.
fn ctrl_only(m: Modifiers) -> bool {
    m.control && !m.alt
}

impl TextArea {
    /// The byte offset under window position `p` (above the text: its first line, below: its last).
    pub(super) fn index_at(&self, p: Point<Pixels>, window: &Window) -> usize {
        let Some(layout) = &self.layout else { return 0 };
        let origin = layout.line_origin(0, self.scroll);
        let line = ((p.y - origin.y) / layout.line_height).floor().max(0.0) as usize;
        let line = line.min(self.lines.len() - 1);
        self.offset_in_line(line, p.x - origin.x, window)
    }

    /// The caret one line up or down (`lines` negative: up), keeping its column.
    fn vertical(&mut self, lines: isize, select: bool, window: &Window, cx: &mut Context<Self>) {
        let c = self.cursor();
        let goal = self.goal_x.unwrap_or_else(|| self.x_of(c, window));
        let line = self.lines.line_of(c).saturating_add_signed(lines).min(self.lines.len() - 1);
        let to = match lines {
            _ if lines < 0 && self.lines.line_of(c) == 0 => 0,
            _ if lines > 0 && self.lines.line_of(c) == self.lines.len() - 1 => self.text.len(),
            _ => self.offset_in_line(line, goal, window),
        };
        if select {
            self.select_to(to, cx)
        } else {
            self.move_to(to, cx)
        }
        self.goal_x = Some(goal);
    }

    /// Lines in view (Page Up / Down).
    fn page(&self) -> isize {
        self.layout.as_ref().map_or(20, |l| ((l.viewport() / l.line_height).floor() as isize - 1).max(1))
    }

    pub(super) fn key_down(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // A key that types a character with its modifiers (AltGr, a dead key): the text comes through the input
        // handler.
        if e.prefer_character_input {
            return;
        }
        let m = e.keystroke.modifiers;
        // Alt+Left / Right are Back / Forward of the window.
        if m.alt && !m.control && matches!(e.keystroke.key.as_str(), "left" | "right") {
            return;
        }
        let (word, ctrl, shift) = (m.control, ctrl_only(m), m.shift);
        let c = self.cursor();
        let line = self.lines.line_of(c);
        let goal = self.goal_x.take();
        let go = |area: &mut Self, to: usize, cx: &mut Context<Self>| {
            if shift { area.select_to(to, cx) } else { area.move_to(to, cx) }
        };
        match e.keystroke.key.as_str() {
            "left" => {
                let to = if word { self.word_start(c) } else { self.previous_boundary(c) };
                let collapse = !shift && !word && !self.selected.is_empty();
                go(self, if collapse { self.selected.start } else { to }, cx)
            }
            "right" => {
                let to = if word { self.word_end(c) } else { self.next_boundary(c) };
                let collapse = !shift && !word && !self.selected.is_empty();
                go(self, if collapse { self.selected.end } else { to }, cx)
            }
            "up" | "down" | "pageup" | "pagedown" if !(word && matches!(e.keystroke.key.as_str(), "up" | "down")) => {
                self.goal_x = goal;
                let step = if e.keystroke.key.starts_with("page") { self.page() } else { 1 };
                let lines = if matches!(e.keystroke.key.as_str(), "up" | "pageup") { -step } else { step };
                self.vertical(lines, shift, window, cx);
            }
            "home" if word => go(self, 0, cx),
            "end" if word => go(self, self.text.len(), cx),
            "home" => {
                // To the first non-blank of the line, then to its very start.
                let range = self.line_range(line);
                let indent = range.start + self.text[range.clone()].len()
                    - self.text[range.clone()].trim_start_matches([' ', '\t']).len();
                go(self, if c == indent { range.start } else { indent }, cx)
            }
            "end" => go(self, self.line_range(line).end, cx),
            "backspace" if !self.read_only => {
                let to = if word { self.word_start(c) } else { self.previous_boundary(c) };
                self.delete_to(to, Edit::Deleting, cx)
            }
            "delete" if !self.read_only => {
                let to = if word { self.word_end(c) } else { self.next_boundary(c) };
                self.delete_to(to, Edit::Deleting, cx)
            }
            "enter" if !self.read_only && !m.control && !m.alt => {
                self.edit(Edit::Other, self.selected.clone(), "\n", cx)
            }
            "tab" if !self.read_only && !self.tab_moves_focus && !m.control && !m.alt && !shift => {
                self.edit(Edit::Typing, self.selected.clone(), "\t", cx)
            }
            "a" if ctrl => self.select_all(cx),
            "c" | "insert" if ctrl => self.copy(cx),
            "x" if ctrl => {
                self.copy(cx);
                if self.selected.is_empty() {
                    // Without a selection: the whole line, as in most editors.
                    let range = self.line_range(line);
                    cx.write_to_clipboard(ClipboardItem::new_string(format!("{}\n", &self.text[range.clone()])));
                    let end = (range.end + 1).min(self.text.len());
                    self.edit(Edit::Other, range.start..end, "", cx);
                } else {
                    self.delete_to(c, Edit::Other, cx);
                }
            }
            "z" if ctrl => self.undo(shift, cx),
            "y" if ctrl => self.undo(true, cx),
            "v" if ctrl => self.paste(cx),
            "insert" if shift => self.paste(cx),
            // Typed text arrives through the input handler; commands and the rest bubble up.
            _ => {
                self.goal_x = goal;
                return;
            }
        }
        cx.stop_propagation();
    }

    fn copy(&self, cx: &mut Context<Self>) {
        if !self.selected.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.text[self.selected.clone()].to_owned()));
        }
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let text = text.replace("\r\n", "\n").replace('\r', "\n");
            self.edit(Edit::Other, self.selected.clone(), &text, cx);
        }
    }

    fn mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus(window, cx);
        let Some((thumb, bounds)) = self.layout.as_ref().map(|l| (l.thumb, l.bounds)) else { return };
        if let Some((top, len)) = thumb
            && e.position.x >= bounds.right() - px(BAR)
        {
            // On the thumb: drag it; beside it: jump there and drag from its middle.
            let y = e.position.y - bounds.top();
            let grab = if y >= top && y <= top + len { y - top } else { len / 2.0 };
            self.thumb_drag = Some(grab);
            self.drag_thumb(e.position.y, cx);
            return;
        }
        let at = self.index_at(e.position, window);
        self.goal_x = None;
        match e.click_count {
            2 => {
                let start = self.word_start(self.next_boundary(at).min(self.text.len()));
                let end = self.word_end(start);
                (self.selected, self.reversed) = (start..end.max(start), false);
                cx.notify();
            }
            n if n >= 3 => {
                let range = self.line_range(self.lines.line_of(at));
                (self.selected, self.reversed) = (range.start..(range.end + 1).min(self.text.len()), false);
                cx.notify();
            }
            _ => {
                self.selecting = true;
                if e.modifiers.shift { self.select_to(at, cx) } else { self.move_to(at, cx) }
            }
        }
    }

    fn drag_thumb(&mut self, y: Pixels, cx: &mut Context<Self>) {
        let (Some(grab), Some(layout)) = (self.thumb_drag, &self.layout) else { return };
        let Some((_, len)) = layout.thumb else { return };
        let room = layout.bounds.size.height - len;
        if room > Pixels::ZERO {
            let fraction = ((y - layout.bounds.top() - grab) / room).clamp(0.0, 1.0);
            self.scroll.y = layout.max_scroll_y * fraction;
            cx.notify();
        }
    }

    fn mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        (self.selecting, self.thumb_drag) = (false, None);
    }

    fn mouse_move(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if e.pressed_button != Some(MouseButton::Left) {
            return;
        }
        if self.thumb_drag.is_some() {
            self.drag_thumb(e.position.y, cx);
        } else if self.selecting {
            let at = self.index_at(e.position, window);
            self.select_to(at, cx);
        }
    }

    fn wheel(&mut self, e: &ScrollWheelEvent, _: &mut Window, cx: &mut Context<Self>) {
        let line_height = self.layout.as_ref().map_or(px(18.0), |l| l.line_height);
        let mut delta = e.delta.pixel_delta(line_height);
        // Shift+wheel scrolls sideways.
        if e.modifiers.shift && delta.x == Pixels::ZERO {
            (delta.x, delta.y) = (delta.y, Pixels::ZERO);
        }
        self.scroll.x = (self.scroll.x - delta.x).max(Pixels::ZERO);
        self.scroll.y = (self.scroll.y - delta.y).max(Pixels::ZERO);
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for TextArea {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.try_global::<crate::shared::Shared>().map(|s| s.settings.theme).unwrap_or_default();
        let palette = crate::theme::palette(theme, window);
        div()
            .id("text_area")
            .size_full()
            .overflow_hidden()
            // Its key context counts as a text field: plain keys type, the window's plain-key shortcuts wait.
            .key_context("TextInput TextArea")
            .track_focus(&self.focus)
            .cursor(CursorStyle::IBeam)
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_scroll_wheel(cx.listener(Self::wheel))
            .child(AreaElement { area: cx.entity(), palette })
    }
}

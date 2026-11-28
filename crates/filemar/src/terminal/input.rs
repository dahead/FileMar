//! Input for a focused terminal: keys become shell input, Ctrl+C copies when something is selected (else it
//! interrupts), Ctrl+Shift+C copies, Ctrl+V / Ctrl+Shift+V / Shift+Insert paste (bracketed when the program asked
//! for it), Shift+PageUp/PageDown scroll the history. Printable text arrives through the input handler
//! ([`super::ime`]), so input methods and dead keys work. The pointer selects (double click: word, triple click:
//! line) or, when the program asked for it, is reported to the program.

use super::TermSession;
use super::view::Selection;
use crate::commands::key::Key;
use crate::widgets::drag;
use filemar_term::{self as terminal, Mods, MouseButton, MouseEvent};
use filemar_term::{Modes, MouseMode};
use gpui::{
    AnyElement, ClipboardItem, Context, KeyDownEvent, Keystroke, MouseDownEvent, MouseMoveEvent, Pixels, Point,
    ScrollDelta, ScrollWheelEvent, Window,
};

/// Shortcuts that stay with the app while a terminal has the keyboard: Ctrl+Shift combinations (except copy, paste
/// and history scrolling), tab switching, the shell toggle and closing the window. Everything else goes to the shell.
pub(crate) fn reserved(ks: &Keystroke) -> bool {
    let m = ks.modifiers;
    let key = Key::of(ks);
    m.platform
        || (m.control && m.shift && !matches!(key, Some(Key::C | Key::V | Key::PageUp | Key::PageDown)))
        || (m.control
            && (matches!(key, Some(Key::Tab | Key::Backtick))
                || matches!(ks.key.as_str(), "~" | "^" | "°" | "dead_circumflex")))
        || (m.alt && key == Some(Key::F4))
}

fn mods(m: gpui::Modifiers) -> Mods {
    Mods { shift: m.shift, alt: m.alt, ctrl: m.control }
}

/// GPUI key → terminal key. Plain characters come as text instead; AltGr (Ctrl+Alt on Windows) too.
fn map_key(ks: &Keystroke, m: gpui::Modifiers) -> Option<terminal::Key> {
    use terminal::Key as K;
    Some(match Key::of(ks) {
        Some(Key::Enter) => K::Enter,
        Some(Key::Tab) => K::Tab,
        Some(Key::Backspace) => K::Backspace,
        Some(Key::Escape) => K::Escape,
        Some(Key::ArrowUp) => K::Up,
        Some(Key::ArrowDown) => K::Down,
        Some(Key::ArrowLeft) => K::Left,
        Some(Key::ArrowRight) => K::Right,
        Some(Key::Home) => K::Home,
        Some(Key::End) => K::End,
        Some(Key::PageUp) => K::PageUp,
        Some(Key::PageDown) => K::PageDown,
        Some(Key::Insert) => K::Insert,
        Some(Key::Delete) => K::Delete,
        Some(f) if f.is_function_key() => K::F(f.name()[1..].parse().ok()?),
        // Plain and Alt characters arrive as text; Ctrl+Alt is AltGr on Windows (text as well).
        _ if !m.control || m.alt => return None,
        Some(Key::Space) => K::Char(' '),
        _ => {
            let mut chars = ks.key.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => K::Char(c.to_ascii_lowercase()),
                _ => return None,
            }
        }
    })
}

impl TermSession {
    /// Sends typed input: follows the output again and ends the selection (like Windows Terminal).
    pub(super) fn typed(&mut self, bytes: Vec<u8>) {
        if bytes.is_empty() {
            return;
        }
        self.view.scroll = 0;
        self.view.selection = None;
        self.write(bytes);
    }

    /// The selected text, if any.
    pub(crate) fn selected_text(&self) -> Option<String> {
        let (a, b) = self.view.selection?.range();
        Some(self.term().text(a, b))
    }

    pub(crate) fn copy(&self, cx: &mut Context<Self>) {
        if let Some(text) = self.selected_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    pub(crate) fn paste(&mut self, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) else { return };
        let mut out = Vec::new();
        terminal::encode_paste(&text, &self.modes(), &mut out);
        self.typed(out);
        cx.notify();
    }

    pub(super) fn key_down(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let ks = &e.keystroke;
        if reserved(ks) {
            return; // bubbles up to the window's shortcuts
        }
        let m = ks.modifiers;
        let has_selection = self.view.selection.is_some();
        let modes = self.modes();
        let mut out = Vec::new();
        let key = Key::of(ks);
        match key {
            Some(Key::C) if m.control && !m.alt && (m.shift || has_selection) => self.copy(cx),
            Some(Key::Insert) if m.control && !m.shift && has_selection => self.copy(cx),
            Some(Key::V) if m.control && !m.alt => self.paste(cx),
            Some(Key::Insert) if m.shift && !m.control => self.paste(cx),
            Some(Key::PageUp | Key::PageDown) if m.shift && !m.control && !m.alt => {
                let page = self.term().lines().saturating_sub(1).max(1);
                let history = self.term().history_len();
                self.view.scroll = if key == Some(Key::PageUp) {
                    (self.view.scroll + page).min(history)
                } else {
                    self.view.scroll.saturating_sub(page)
                };
            }
            _ => {
                if let Some(k) = map_key(ks, m) {
                    terminal::encode_key(k, mods(m), &modes, &mut out);
                } else if m.alt && !m.control {
                    // Alt+character: ESC in front (the platform sends no text for Alt combinations).
                    let text = ks.key_char.clone().unwrap_or_else(|| ks.key.clone());
                    if text.chars().count() != 1 {
                        return;
                    }
                    out.push(0x1b);
                    out.extend_from_slice(text.as_bytes());
                } else {
                    return; // printable text: arrives through the input handler
                }
            }
        }
        cx.stop_propagation();
        self.typed(out);
        cx.notify();
    }

    fn grid(&self) -> (usize, usize) {
        let t = self.term();
        (t.cols(), t.lines())
    }

    fn reporting(&self, shift: bool) -> bool {
        self.modes().mouse != MouseMode::Off && !shift
    }

    pub(super) fn mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let (cols, lines) = self.grid();
        let (row, col) = self.view.cell_at(e.position, cols, lines);
        if self.reporting(e.modifiers.shift) {
            let Some(b) = mouse_button(e.button) else { return };
            let mut out = Vec::new();
            terminal::encode_mouse(MouseEvent::Press(b), col, row, mods(e.modifiers), &self.modes(), &mut out);
            self.view.mouse_down = Some(b);
            self.view.last_cell = (row, col);
            self.write(out);
            cx.stop_propagation();
            return;
        }
        if e.button != gpui::MouseButton::Left {
            return; // right click: the area's context menu
        }
        let clicks = ((e.click_count.max(1) - 1) % 3 + 1) as u8;
        self.view.select_by = clicks;
        let unit = self.unit_at(row, col, clicks);
        self.view.selection = (clicks > 1).then_some(Selection { anchor: unit, head: unit });
        self.view.drag_anchor = Some(unit);
        cx.notify();
    }

    /// Cell, word or line under (`row`, `col`) as a selection unit.
    fn unit_at(&self, row: usize, col: usize, by: u8) -> ((u64, usize), (u64, usize)) {
        let (cols, _) = self.grid();
        let t = self.term();
        let line = t.view_line(self.view.scroll, row);
        match by {
            3 => ((line, 0), (line, cols - 1)),
            2 => t.word_at(line, col).map_or(((line, col), (line, col)), |(a, b)| ((line, a), (line, b))),
            _ => ((line, col), (line, col)),
        }
    }

    /// Pointer moves while a button is held (anywhere in the window): selection or reported motion.
    fn drag_to(&mut self, at: Point<Pixels>, _: &mut Window, cx: &mut Context<Self>) {
        let (cols, lines) = self.grid();
        let (row, col) = self.view.cell_at(at, cols, lines);
        if let Some(held) = self.view.mouse_down {
            self.report_motion(held, row, col, gpui::Modifiers::default());
            return;
        }
        let Some(anchor) = self.view.drag_anchor else { return };
        let head = self.unit_at(row, col, self.view.select_by.max(1));
        if self.view.select_by > 1 || anchor != head {
            let selection = Some(Selection { anchor, head });
            if self.view.selection != selection {
                self.view.selection = selection;
                cx.notify();
            }
        }
    }

    fn report_motion(&mut self, held: MouseButton, row: usize, col: usize, m: gpui::Modifiers) {
        if (row, col) == self.view.last_cell {
            return;
        }
        self.view.last_cell = (row, col);
        let mut out = Vec::new();
        terminal::encode_mouse(MouseEvent::Motion(held), col, row, mods(m), &self.modes(), &mut out);
        self.write(out);
    }

    /// The button went up (anywhere in the window).
    fn drag_end(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.view.drag_anchor = None;
        if let Some(b) = self.view.mouse_down.take() {
            let (row, col) = self.view.last_cell;
            let mut out = Vec::new();
            terminal::encode_mouse(MouseEvent::Release(b), col, row, Mods::default(), &self.modes(), &mut out);
            self.write(out);
        }
        cx.notify();
    }

    /// Hovering without a button: reported to programs that track all motion (mode 1003).
    pub(super) fn mouse_move(&mut self, e: &MouseMoveEvent, _: &mut Window, _: &mut Context<Self>) {
        if e.pressed_button.is_none() && self.reporting(e.modifiers.shift) {
            let (cols, lines) = self.grid();
            let (row, col) = self.view.cell_at(e.position, cols, lines);
            self.report_motion(MouseButton::None, row, col, e.modifiers);
        }
    }

    /// While a button is held: follows the pointer outside the view, too.
    pub(super) fn drag_tracker(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        (self.view.drag_anchor.is_some() || self.view.mouse_down.is_some())
            .then(|| drag::tracker(cx, Self::drag_to, Self::drag_end))
    }

    /// Wheel: reported to the program, arrow keys in full-screen programs without mouse support, else the history.
    pub(super) fn scroll_wheel(&mut self, e: &ScrollWheelEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (cols, lines) = self.grid();
        let delta = match e.delta {
            ScrollDelta::Lines(l) => l.y,
            ScrollDelta::Pixels(p) => f32::from(p.y) / f32::from(self.view.cell.height).max(1.0),
        };
        self.view.wheel += delta;
        let steps = self.view.wheel.trunc() as isize;
        self.view.wheel -= steps as f32;
        if steps == 0 {
            return;
        }
        let modes: Modes = self.modes();
        let (row, col) = self.view.cell_at(e.position, cols, lines);
        let m = mods(e.modifiers);
        let mut out = Vec::new();
        for _ in 0..steps.unsigned_abs() {
            let up = steps > 0;
            if modes.mouse != MouseMode::Off {
                let ev = if up { MouseEvent::WheelUp } else { MouseEvent::WheelDown };
                terminal::encode_mouse(ev, col, row, m, &modes, &mut out);
            } else if modes.alt_screen {
                let key = if up { terminal::Key::Up } else { terminal::Key::Down };
                terminal::encode_key(key, Mods::default(), &modes, &mut out);
            } else {
                let history = self.term().history_len();
                self.view.scroll =
                    if up { (self.view.scroll + 1).min(history) } else { self.view.scroll.saturating_sub(1) };
            }
        }
        self.write(out);
        cx.stop_propagation();
        cx.notify();
    }
}

fn mouse_button(b: gpui::MouseButton) -> Option<MouseButton> {
    match b {
        gpui::MouseButton::Left => Some(MouseButton::Left),
        gpui::MouseButton::Middle => Some(MouseButton::Middle),
        gpui::MouseButton::Right => Some(MouseButton::Right),
        _ => None,
    }
}

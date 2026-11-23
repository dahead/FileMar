//! Keyboard handling of the list: arrow keys (in every view's geometry), Page Up/Down, Home/End (Shift extends,
//! Ctrl moves only the focus, Ctrl+Space toggles), Backspace goes up, and type-ahead: typing jumps to the next item
//! starting with the typed text; repeating one letter cycles through the items starting with it; a pause or Esc
//! starts a new input. Everything else (Enter, F2, Ctrl+A, Del, …) bubbles up to the window's command keymap.

use super::FileList;
use super::layout::Nav;
use super::selection::row_of;
use crate::theme::metrics as m;
use gpui::{Context, KeyDownEvent, Modifiers, Window};
use std::time::Instant;

#[derive(Default)]
pub(super) struct TypeAhead {
    text: String,
    last: Option<Instant>,
}

impl TypeAhead {
    pub fn reset(&mut self) {
        self.text.clear();
    }

    /// The text collected so far, while it is still being typed.
    pub fn active(&self) -> Option<&str> {
        let fresh = self.last.is_some_and(|last| last.elapsed().as_secs_f64() <= m::TYPE_AHEAD_RESET);
        (fresh && !self.text.is_empty()).then_some(self.text.as_str())
    }
}

impl FileList {
    pub(super) fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.rename.is_some() {
            return;
        }
        if self.is_fps() {
            if self.fps_key_down(event, window, cx) {
                cx.stop_propagation();
            }
            return;
        }
        if self.is_plat() {
            if self.plat_key_down(event, cx) {
                cx.stop_propagation();
            }
            return;
        }
        let ks = &event.keystroke;
        if self.is_landscape() && self.scape_key_down(ks, cx) {
            cx.stop_propagation();
            return;
        }
        if self.is_timeline() && self.timeline_key_down(ks, cx) {
            cx.stop_propagation();
            return;
        }
        if self.is_metro() && self.metro_key_down(ks, cx) {
            cx.stop_propagation();
            return;
        }
        if self.is_space() && self.space_key_down(ks, cx) {
            cx.stop_propagation();
            return;
        }
        if self.is_calendar() && self.calendar_key_down(ks, cx) {
            cx.stop_propagation();
            return;
        }
        if self.is_library() && self.library_key_down(ks, cx) {
            cx.stop_propagation();
            return;
        }
        let mods = ks.modifiers;
        let command = mods.control || mods.platform;
        let nav = match ks.key.as_str() {
            "up" => Nav::Up,
            "down" => Nav::Down,
            "left" => Nav::Left,
            "right" => Nav::Right,
            "pageup" => Nav::PageUp,
            "pagedown" => Nav::PageDown,
            "home" => Nav::Home,
            "end" => Nav::End,
            "space" if command && !mods.alt => {
                if let Some(item) = self.sel.cursor {
                    self.sel.toggle(item);
                    self.keyboard_focus = true;
                    cx.notify();
                }
                cx.stop_propagation();
                return;
            }
            "backspace" if !command && !mods.alt && !mods.shift => {
                cx.stop_propagation();
                return self.go_up(cx);
            }
            "escape" => {
                // Esc also reaches the window (closing quick look, stopping a search).
                self.type_ahead.reset();
                return;
            }
            _ => {
                if !command
                    && !mods.alt
                    && let Some(text) = ks.key_char.as_deref()
                    && !text.chars().any(char::is_control)
                    && self.type_ahead(text, cx)
                {
                    cx.stop_propagation();
                }
                return;
            }
        };
        // Alt+arrows are commands (back, forward, up).
        if !mods.alt {
            cx.stop_propagation();
            self.navigate_key(nav, mods, cx);
        }
    }

    pub(super) fn key_up(&mut self, event: &gpui::KeyUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if self.is_landscape() {
            self.scape_key_up(&event.keystroke);
        }
        if self.is_fps() {
            self.fps_key_up(&event.keystroke, cx);
        }
        if self.is_plat() {
            self.plat_key_up(&event.keystroke, cx);
        }
    }

    fn navigate_key(&mut self, nav: Nav, mods: Modifiers, cx: &mut Context<Self>) {
        let n = self.view.len();
        if n == 0 {
            return;
        }
        self.type_ahead.reset();
        let page = self.layout.page(self.scroll.viewport());
        let target = match self.sel.cursor.and_then(|c| row_of(&self.view, c)) {
            None => 0,
            Some(row) => match self.layout.step(row, nav, page, n) {
                Some(t) => t,
                None => return,
            },
        };
        self.move_to(target, mods, cx);
    }

    fn move_to(&mut self, row: usize, mods: Modifiers, cx: &mut Context<Self>) {
        let item = self.view[row];
        let command = mods.control || mods.platform;
        if mods.shift {
            self.sel.select_range(&self.view, row, command);
        } else if command {
            self.sel.cursor = Some(item);
        } else {
            self.sel.select_only(item);
        }
        self.scroll.to_item = Some(item);
        self.keyboard_focus = true;
        cx.notify();
    }

    /// Returns whether the text was taken (Space alone is left to quick look).
    fn type_ahead(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let now = Instant::now();
        let ta = &mut self.type_ahead;
        if ta.last.is_none_or(|last| now.duration_since(last).as_secs_f64() > m::TYPE_AHEAD_RESET) {
            ta.text.clear();
        }
        ta.last = Some(now);
        if ta.text.is_empty() && text.trim().is_empty() {
            return false; // Space alone is quick look, not a search.
        }
        let lower = text.to_lowercase();
        // A new search starts after the focused item (like Explorer); a growing prefix may stay on it.
        let fresh = ta.text.is_empty();
        // "a", "a", "a": cycles through the items starting with "a".
        let mut chars = ta.text.chars();
        let repeating = lower.chars().count() == 1 && chars.clone().count() >= 1 && chars.all(|c| lower.starts_with(c));
        ta.text.push_str(&lower);
        let (prefix, skip_current) = if repeating { (lower, true) } else { (ta.text.clone(), fresh) };
        if self.is_metro() && !self.metro_board_keys() {
            self.metro_type_ahead(&prefix, skip_current, cx);
            self.scape_type_ahead_typed(cx);
            return true;
        }
        if self.is_library() {
            self.library_type_ahead(&prefix, skip_current, cx);
            return true;
        }
        let n = self.view.len();
        if n == 0 {
            return true;
        }
        self.scape_type_ahead_typed(cx);
        let start = self.sel.cursor.and_then(|c| row_of(&self.view, c)).unwrap_or(0) + skip_current as usize;
        let found = (0..n)
            .map(|k| (start + k) % n)
            .find(|&row| self.listing.lower(self.view[row] as usize).starts_with(&prefix));
        if let Some(row) = found {
            self.move_to(row, Modifiers::none(), cx);
        }
        true
    }
}

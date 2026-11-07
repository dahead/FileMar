//! Keyboard handling of the list: arrow keys, Page Up/Down, Home/End (Shift extends, Ctrl moves only the focus,
//! Ctrl+Space toggles), Enter opens, Backspace goes up, and type-ahead: typing jumps to the next item starting with
//! the typed text; repeating one letter cycles through the items starting with it; a pause or Esc starts anew.
//! The commands (Ctrl+A, F2, Del, …) come with the command registry (phase 17, stage 3).

use super::FileList;
use super::selection::row_of;
use crate::theme::metrics as m;
use gpui::{Context, KeyDownEvent, Modifiers, ScrollStrategy, Window};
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
}

#[derive(Clone, Copy)]
enum Nav {
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
}

impl FileList {
    pub(super) fn key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let mods = ks.modifiers;
        let plain = !mods.control && !mods.alt && !mods.platform;
        let nav = match ks.key.as_str() {
            "up" => Nav::Up,
            "down" => Nav::Down,
            "pageup" => Nav::PageUp,
            "pagedown" => Nav::PageDown,
            "home" => Nav::Home,
            "end" => Nav::End,
            "space" if mods.control => {
                if let Some(item) = self.sel.cursor {
                    self.sel.toggle(item);
                    cx.notify();
                }
                return;
            }
            "enter" if plain && !mods.shift => {
                if let Some(row) = self.cursor_row() {
                    self.open_row(row, cx);
                }
                return;
            }
            "backspace" if plain && !mods.shift => return self.go_up(cx),
            "escape" => return self.type_ahead.reset(),
            _ => {
                if plain && let Some(text) = ks.key_char.as_deref() {
                    self.type_ahead(text, cx);
                }
                return;
            }
        };
        // Alt+arrows are commands (back, forward, up).
        if !mods.alt {
            self.navigate_key(nav, mods, cx);
        }
    }

    fn cursor_row(&self) -> Option<usize> {
        self.sel.cursor.and_then(|c| row_of(&self.view, c))
    }

    /// Rows that fit into the list's viewport (Page Up/Down step).
    fn page_rows(&self) -> usize {
        let height = f32::from(self.scroll.0.borrow().base_handle.bounds().size.height);
        ((height / m::LIST_ROW_HEIGHT) as usize).saturating_sub(1).max(1)
    }

    fn navigate_key(&mut self, nav: Nav, mods: Modifiers, cx: &mut Context<Self>) {
        let n = self.view.len();
        if n == 0 {
            return;
        }
        self.type_ahead.reset();
        let page = self.page_rows();
        let target = match self.cursor_row() {
            None => 0,
            Some(row) => match nav {
                Nav::Up => row.saturating_sub(1),
                Nav::Down => (row + 1).min(n - 1),
                Nav::PageUp => row.saturating_sub(page),
                Nav::PageDown => (row + page).min(n - 1),
                Nav::Home => 0,
                Nav::End => n - 1,
            },
        };
        self.move_to(target, mods, cx);
    }

    fn move_to(&mut self, row: usize, mods: Modifiers, cx: &mut Context<Self>) {
        let item = self.view[row];
        if mods.shift {
            self.sel.select_range(&self.view, row, mods.control);
        } else if mods.control {
            self.sel.cursor = Some(item);
        } else {
            self.sel.select_only(item);
        }
        self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn type_ahead(&mut self, text: &str, cx: &mut Context<Self>) {
        let now = Instant::now();
        let ta = &mut self.type_ahead;
        if ta.last.is_none_or(|last| now.duration_since(last).as_secs_f64() > m::TYPE_AHEAD_RESET) {
            ta.text.clear();
        }
        ta.last = Some(now);
        if ta.text.is_empty() && text.trim().is_empty() {
            return; // Space alone is quick look, not a search.
        }
        let lower = text.to_lowercase();
        // A new search starts after the focused item (like Explorer); a growing prefix may stay on it.
        let fresh = ta.text.is_empty();
        // "a", "a", "a": cycles through the items starting with "a".
        let mut chars = ta.text.chars();
        let repeating = lower.chars().count() == 1 && chars.clone().count() >= 1 && chars.all(|c| lower.starts_with(c));
        ta.text.push_str(&lower);
        let (prefix, skip_current) = if repeating { (lower, true) } else { (ta.text.clone(), fresh) };
        let n = self.view.len();
        if n == 0 {
            return;
        }
        let start = self.cursor_row().unwrap_or(0) + skip_current as usize;
        let found = (0..n)
            .map(|k| (start + k) % n)
            .find(|&row| self.listing.lower(self.view[row] as usize).starts_with(&prefix));
        if let Some(row) = found {
            self.move_to(row, Modifiers::none(), cx);
        }
    }
}

//! Keyboard handling of the list: arrow keys, Page Up/Down, Home/End (Shift extends, Ctrl moves only the focus,
//! Ctrl+Space toggles), Backspace goes up, and type-ahead: typing jumps to the next item starting with the typed
//! text; repeating one letter cycles through the items starting with it; a pause or Esc starts a new input.

use super::layout::Nav;
use super::selection::row_of;
use super::{Env, FileList};
use crate::theme::metrics as m;
use egui::{Event, Key, Modifiers, Ui};

#[derive(Default)]
pub(super) struct TypeAhead {
    text: String,
    last: f64,
}

impl TypeAhead {
    pub fn reset(&mut self) {
        self.text.clear();
    }
}

enum Input {
    Nav(Nav, Modifiers),
    ToggleCursor,
    Up,
    Text(String, f64),
    /// Esc: the next typed text starts a new type-ahead input.
    EndTypeAhead,
}

pub(super) fn handle(list: &mut FileList, ui: &Ui, env: &mut Env) {
    if ui.ctx().text_edit_focused() {
        return;
    }
    let inputs: Vec<Input> = ui.input(|i| {
        if i.events.is_empty() {
            return Vec::new();
        }
        i.events
            .iter()
            .filter_map(|e| match e {
                Event::Key { key, pressed: true, modifiers, .. } => key_input(*key, *modifiers),
                Event::Text(t) if !i.modifiers.command && !i.modifiers.alt => Some(Input::Text(t.clone(), i.time)),
                _ => None,
            })
            .collect()
    });
    for input in inputs {
        match input {
            Input::Nav(nav, mods) => navigate(list, nav, mods),
            Input::ToggleCursor => {
                if let Some(item) = list.sel.cursor {
                    list.sel.toggle(item);
                    list.keyboard_focus = true;
                }
            }
            Input::Up => list.go_up(env.settings),
            Input::Text(text, time) => type_ahead(list, &text, time),
            Input::EndTypeAhead => list.type_ahead.reset(),
        }
    }
}

fn key_input(key: Key, mods: Modifiers) -> Option<Input> {
    let nav = match key {
        Key::ArrowUp => Nav::Up,
        Key::ArrowDown => Nav::Down,
        Key::ArrowLeft => Nav::Left,
        Key::ArrowRight => Nav::Right,
        Key::PageUp => Nav::PageUp,
        Key::PageDown => Nav::PageDown,
        Key::Home => Nav::Home,
        Key::End => Nav::End,
        Key::Space if mods.command => return Some(Input::ToggleCursor),
        Key::Backspace if !mods.any() => return Some(Input::Up),
        Key::Escape => return Some(Input::EndTypeAhead),
        _ => return None,
    };
    // Alt+arrows are commands (back, forward, up).
    (!mods.alt).then_some(Input::Nav(nav, mods))
}

fn navigate(list: &mut FileList, nav: Nav, mods: Modifiers) {
    let n = list.view.len();
    if n == 0 {
        return;
    }
    list.type_ahead.reset();
    let page = list.layout.page(list.viewport);
    let target = match list.sel.cursor.and_then(|c| row_of(&list.view, c)) {
        None => 0,
        Some(row) => match list.layout.step(row, nav, page, n) {
            Some(t) => t,
            None => return,
        },
    };
    move_to(list, target, mods);
}

fn move_to(list: &mut FileList, row: usize, mods: Modifiers) {
    let item = list.view[row];
    if mods.shift {
        list.sel.select_range(&list.view, row, mods.command);
    } else if mods.command {
        list.sel.cursor = Some(item);
    } else {
        list.sel.select_only(item);
    }
    list.scroll_to = Some(item);
    list.keyboard_focus = true;
}

fn type_ahead(list: &mut FileList, text: &str, time: f64) {
    let ta = &mut list.type_ahead;
    if time - ta.last > m::TYPE_AHEAD_RESET {
        ta.text.clear();
    }
    ta.last = time;
    if ta.text.is_empty() && text.trim().is_empty() {
        return; // Space alone is quick look, not a search.
    }
    let lower = text.to_lowercase();
    // A new search starts after the focused item (like Explorer); a growing prefix may stay on it.
    let fresh = ta.text.is_empty();
    // "a", "a", "a": cycles through the items starting with "a".
    let mut chars = ta.text.chars();
    let repeating = lower.chars().count() == 1 && chars.clone().count() >= 1 && chars.all(|c| lower.starts_with(c));
    let (prefix, skip_current) = if repeating {
        ta.text.push_str(&lower);
        (lower, true)
    } else {
        ta.text.push_str(&lower);
        (ta.text.clone(), fresh)
    };
    let n = list.view.len();
    if n == 0 {
        return;
    }
    let start = list.sel.cursor.and_then(|c| row_of(&list.view, c)).unwrap_or(0) + skip_current as usize;
    let found =
        (0..n).map(|k| (start + k) % n).find(|&row| list.listing.lower(list.view[row] as usize).starts_with(&prefix));
    if let Some(row) = found {
        move_to(list, row, Modifiers::NONE);
    }
}

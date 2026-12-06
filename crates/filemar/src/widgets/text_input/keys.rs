//! What a key does in a text field, decided from the key and the field's state without a GPUI context; the field
//! ([`super::TextInput::key_down`]) applies it. Alt+Left / Right are left to the window (Back / Forward, as in
//! Explorer's address bar); a key that types a character arrives as text through the input handler.

use super::buffer::{CaretMove, EditBuffer};
use super::event::InputEvent;
use super::history::Edit;
use super::lines::line_at;
use super::options::FieldOptions;
use filemar_core::keys::Key;
use filemar_core::undo::HistoryStep;
use filemar_ui_base::keys::Pressed;
use gpui::{KeyDownEvent, Modifiers};

pub(super) enum KeyAction {
    /// Not the field's: the key goes on to the window (commands) or types through the input handler.
    Pass,
    /// The caret to `to`, or the selection grown to it.
    Caret {
        to: usize,
        how: CaretMove,
    },
    /// Up / Down / Page Up / Page Down in a multi-line field: `by` lines.
    Lines {
        by: isize,
        how: CaretMove,
    },
    /// Deletes the selection, or without one the text between the caret and `to`.
    Delete {
        to: usize,
        kind: Edit,
    },
    Cut,
    SelectAll,
    Copy,
    History(HistoryStep),
    Paste,
    /// Enter in a multi-line field.
    NewLine,
    /// Reported to the owner.
    Event(InputEvent),
}

/// Ctrl for select all / copy / cut / paste: not together with Alt, which is AltGr on Windows.
fn ctrl_only(m: Modifiers) -> bool {
    m.control && !m.alt
}

/// What `e` does in a field holding `buffer`; `rows`: the visible lines of a multi-line field.
pub(super) fn key_action(
    e: &KeyDownEvent,
    buffer: &EditBuffer,
    options: FieldOptions,
    rows: Option<usize>,
) -> KeyAction {
    // A key that types a character with its modifiers (AltGr, a dead key): the text comes through the input
    // handler. AltGr arrives as Ctrl+Alt on Windows – AltGr+A / C / X / V are letters on several layouts.
    if e.prefer_character_input {
        return KeyAction::Pass;
    }
    let m = e.keystroke.modifiers;
    let key = Key::of(&e.keystroke);
    // Alt+Left / Right are Back / Forward of the window, also from a text field.
    if m.alt && !m.control && matches!(key, Some(Key::ArrowLeft | Key::ArrowRight)) {
        return KeyAction::Pass;
    }
    if let Some(rows) = rows
        && let Some(action) = area_action(key, m, buffer, rows as isize)
    {
        return action;
    }
    let word = m.control;
    let ctrl = ctrl_only(m);
    let c = buffer.caret();
    let selected = buffer.selected();
    match key {
        Some(Key::ArrowLeft) => {
            let to = if word { buffer.word_start(c) } else { buffer.previous_boundary(c) };
            let to = if !m.shift && !word && buffer.has_selection() { selected.start } else { to };
            KeyAction::Caret { to, how: CaretMove::of(m) }
        }
        Some(Key::ArrowRight) => {
            let to = if word { buffer.word_end(c) } else { buffer.next_boundary(c) };
            let to = if !m.shift && !word && buffer.has_selection() { selected.end } else { to };
            KeyAction::Caret { to, how: CaretMove::of(m) }
        }
        Some(Key::Home) => KeyAction::Caret { to: 0, how: CaretMove::of(m) },
        Some(Key::End) => KeyAction::Caret { to: buffer.text().len(), how: CaretMove::of(m) },
        Some(Key::Backspace) => {
            let to = if word { buffer.word_start(c) } else { buffer.previous_boundary(c) };
            KeyAction::Delete { to, kind: Edit::Deleting }
        }
        Some(Key::Delete) => {
            let to = if word { buffer.word_end(c) } else { buffer.next_boundary(c) };
            KeyAction::Delete { to, kind: Edit::Deleting }
        }
        Some(Key::A) if ctrl => KeyAction::SelectAll,
        Some(Key::C | Key::Insert) if ctrl => KeyAction::Copy,
        // A masked field is not copied, so it is not cut either (the text would be lost).
        Some(Key::X) if ctrl && !options.masked => KeyAction::Cut,
        Some(Key::Z) if ctrl && m.shift => KeyAction::History(HistoryStep::Redo),
        Some(Key::Z) if ctrl => KeyAction::History(HistoryStep::Undo),
        Some(Key::Y) if ctrl => KeyAction::History(HistoryStep::Redo),
        Some(Key::V) if ctrl => KeyAction::Paste,
        Some(Key::Insert) if m.shift => KeyAction::Paste,
        Some(Key::Enter) => KeyAction::Event(InputEvent::Submit),
        Some(Key::Escape) => KeyAction::Event(InputEvent::Cancel),
        // Tab with Ctrl or Alt is not the field's: Ctrl+Tab goes on to the window (next tab).
        Some(Key::Tab) if m.control || m.alt || m.platform => KeyAction::Pass,
        Some(key @ (Key::ArrowUp | Key::ArrowDown | Key::Tab | Key::PageUp | Key::PageDown))
            if options.forward_keys =>
        {
            KeyAction::Event(if key == Key::Tab && m.shift { InputEvent::BackTab } else { InputEvent::Key(key) })
        }
        // Everything else: typed text arrives through the input handler; commands bubble up.
        _ => KeyAction::Pass,
    }
}

/// The keys of a multi-line field: Enter starts a new line and Ctrl+Enter submits; Up / Down / Page Up / Page Down
/// move between lines; Home / End go to the ends of the line (with Ctrl, the general keys take the ends of the text).
fn area_action(key: Option<Key>, m: Modifiers, buffer: &EditBuffer, rows: isize) -> Option<KeyAction> {
    if m.alt || m.platform {
        return None;
    }
    Some(match key {
        Some(Key::Enter) if m.control => KeyAction::Event(InputEvent::Submit),
        Some(Key::Enter) => KeyAction::NewLine,
        Some(Key::Home | Key::End) if !m.control => {
            let line = line_at(buffer.text(), buffer.caret());
            let to = if key == Some(Key::Home) { line.start } else { line.end };
            KeyAction::Caret { to, how: CaretMove::of(m) }
        }
        Some(Key::ArrowUp) if !m.control => KeyAction::Lines { by: -1, how: CaretMove::of(m) },
        Some(Key::ArrowDown) if !m.control => KeyAction::Lines { by: 1, how: CaretMove::of(m) },
        Some(Key::PageUp) if !m.control => KeyAction::Lines { by: -rows, how: CaretMove::of(m) },
        Some(Key::PageDown) if !m.control => KeyAction::Lines { by: rows, how: CaretMove::of(m) },
        _ => return None,
    })
}

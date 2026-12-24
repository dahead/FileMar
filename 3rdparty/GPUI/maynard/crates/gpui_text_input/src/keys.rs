//! What a key does in a text field, decided from the key and the field's state without a GPUI context; the field
//! ([`super::TextInput::key_down`]) applies it. Alt+Left / Right are left to the window (Back / Forward in many
//! applications), except on macOS, where they move by words; a key that types a character arrives as text through the input handler.

use super::buffer::{CaretMove, EditBuffer};
use super::event::{ForwardedKey, InputEvent};
use super::history::{Edit, UndoStep};
use super::lines::line_at;
use super::options::FieldOptions;
use gpui::{KeyDownEvent, Keystroke, Modifiers, OperatingSystem};

/// The keys a field reacts to; every other key passes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
    Home,
    End,
    PageUp,
    PageDown,
    Backspace,
    Delete,
    Insert,
    Enter,
    Escape,
    Tab,
    A,
    C,
    V,
    X,
    Y,
    Z,
}

impl Key {
    /// The key of `keystroke`, by the name GPUI gives it.
    fn of(keystroke: &Keystroke) -> Option<Key> {
        Some(match keystroke.key.as_str() {
            "left" => Key::ArrowLeft,
            "right" => Key::ArrowRight,
            "up" => Key::ArrowUp,
            "down" => Key::ArrowDown,
            "home" => Key::Home,
            "end" => Key::End,
            "pageup" => Key::PageUp,
            "pagedown" => Key::PageDown,
            "backspace" => Key::Backspace,
            "delete" => Key::Delete,
            "insert" => Key::Insert,
            "enter" => Key::Enter,
            "escape" => Key::Escape,
            "tab" => Key::Tab,
            "a" => Key::A,
            "c" => Key::C,
            "v" => Key::V,
            "x" => Key::X,
            "y" => Key::Y,
            "z" => Key::Z,
            _ => return None,
        })
    }

    /// The key as the owner hears it with `forward_keys`; `None` for keys that are never forwarded.
    fn forwarded(self) -> Option<ForwardedKey> {
        Some(match self {
            Key::ArrowUp => ForwardedKey::Up,
            Key::ArrowDown => ForwardedKey::Down,
            Key::PageUp => ForwardedKey::PageUp,
            Key::PageDown => ForwardedKey::PageDown,
            Key::Tab => ForwardedKey::Tab,
            Key::ArrowLeft
            | Key::ArrowRight
            | Key::Home
            | Key::End
            | Key::Backspace
            | Key::Delete
            | Key::Insert
            | Key::Enter
            | Key::Escape
            | Key::A
            | Key::C
            | Key::V
            | Key::X
            | Key::Y
            | Key::Z => return None,
        })
    }
}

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
    History(UndoStep),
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

/// The rows Up / Down moves the caret by in a paragraph, if `e` is one of them.
pub(super) fn row_step(e: &KeyDownEvent) -> Option<isize> {
    let m = e.keystroke.modifiers;
    if m.control || m.alt || m.platform {
        return None;
    }
    match Key::of(&e.keystroke) {
        Some(Key::ArrowUp) => Some(-1),
        Some(Key::ArrowDown) => Some(1),
        _ => None,
    }
}

/// The Mac's modifiers as the keys below read them: Cmd does there what Ctrl does elsewhere, and the other way round.
fn cmd_as_ctrl(m: Modifiers) -> Modifiers {
    Modifiers {
        control: m.platform,
        platform: m.control,
        ..m
    }
}

/// The moving and deleting keys macOS has of its own: Option goes by words, Cmd to the ends of the line (in a field
/// of one line, of the text) and with Up / Down to the ends of the text.
fn mac_action(
    key: Option<Key>,
    m: Modifiers,
    buffer: &EditBuffer,
    multi_line: bool,
) -> Option<KeyAction> {
    if m.control || m.alt == m.platform {
        return None;
    }
    let c = buffer.caret();
    let text = 0..buffer.text().len();
    let line = if multi_line {
        line_at(buffer.text(), c)
    } else {
        text.clone()
    };
    let caret = |to| KeyAction::Caret {
        to,
        how: CaretMove::of(m),
    };
    let delete = |to| KeyAction::Delete {
        to,
        kind: Edit::Deleting,
    };
    Some(match key? {
        Key::ArrowLeft if m.alt => caret(buffer.word_start(c)),
        Key::ArrowRight if m.alt => caret(buffer.word_end(c)),
        Key::Backspace if m.alt => delete(buffer.word_start(c)),
        Key::Delete if m.alt => delete(buffer.word_end(c)),
        Key::ArrowLeft if m.platform => caret(line.start),
        Key::ArrowRight if m.platform => caret(line.end),
        Key::ArrowUp if m.platform => caret(text.start),
        Key::ArrowDown if m.platform => caret(text.end),
        Key::Backspace if m.platform => delete(line.start),
        _ => return None,
    })
}

/// What `e` does in a field holding `buffer`; `rows`: the visible lines of a multi-line field; `os`: the system whose
/// editing keys count.
pub(super) fn key_action(
    e: &KeyDownEvent,
    buffer: &EditBuffer,
    options: FieldOptions,
    rows: Option<usize>,
    os: OperatingSystem,
) -> KeyAction {
    // A key that types a character with its modifiers (AltGr, a dead key): the text comes through the input
    // handler. AltGr arrives as Ctrl+Alt on Windows – AltGr+A / C / X / V are letters on several layouts.
    if e.prefer_character_input {
        return KeyAction::Pass;
    }
    let mut m = e.keystroke.modifiers;
    let key = Key::of(&e.keystroke);
    if os == OperatingSystem::Mac {
        if let Some(action) = mac_action(key, m, buffer, rows.is_some()) {
            return action;
        }
        m = cmd_as_ctrl(m);
    }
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
            let to = if word {
                buffer.word_start(c)
            } else {
                buffer.previous_boundary(c)
            };
            let to = if !m.shift && !word && buffer.has_selection() {
                selected.start
            } else {
                to
            };
            KeyAction::Caret {
                to,
                how: CaretMove::of(m),
            }
        }
        Some(Key::ArrowRight) => {
            let to = if word {
                buffer.word_end(c)
            } else {
                buffer.next_boundary(c)
            };
            let to = if !m.shift && !word && buffer.has_selection() {
                selected.end
            } else {
                to
            };
            KeyAction::Caret {
                to,
                how: CaretMove::of(m),
            }
        }
        Some(Key::Home) => KeyAction::Caret {
            to: 0,
            how: CaretMove::of(m),
        },
        Some(Key::End) => KeyAction::Caret {
            to: buffer.text().len(),
            how: CaretMove::of(m),
        },
        Some(Key::Backspace) => {
            let to = if word {
                buffer.word_start(c)
            } else {
                buffer.previous_boundary(c)
            };
            KeyAction::Delete {
                to,
                kind: Edit::Deleting,
            }
        }
        Some(Key::Delete) => {
            let to = if word {
                buffer.word_end(c)
            } else {
                buffer.next_boundary(c)
            };
            KeyAction::Delete {
                to,
                kind: Edit::Deleting,
            }
        }
        Some(Key::A) if ctrl => KeyAction::SelectAll,
        Some(Key::C | Key::Insert) if ctrl => KeyAction::Copy,
        // A masked field is not copied, so it is not cut either (the text would be lost).
        Some(Key::X) if ctrl && !options.masked => KeyAction::Cut,
        Some(Key::Z) if ctrl && m.shift => KeyAction::History(UndoStep::Redo),
        Some(Key::Z) if ctrl => KeyAction::History(UndoStep::Undo),
        Some(Key::Y) if ctrl => KeyAction::History(UndoStep::Redo),
        Some(Key::V) if ctrl => KeyAction::Paste,
        Some(Key::Insert) if m.shift => KeyAction::Paste,
        Some(Key::Enter) => KeyAction::Event(InputEvent::Submit),
        Some(Key::Escape) => KeyAction::Event(InputEvent::Cancel),
        // Tab with Ctrl or Alt is not the field's: Ctrl+Tab goes on to the window (next tab).
        Some(Key::Tab) if m.control || m.alt || m.platform => KeyAction::Pass,
        Some(Key::Tab) if options.forward_keys && m.shift => KeyAction::Event(InputEvent::BackTab),
        Some(key)
            if options.forward_keys
                && let Some(forwarded) = key.forwarded() =>
        {
            KeyAction::Event(InputEvent::Key(forwarded))
        }
        // Everything else: typed text arrives through the input handler; commands bubble up.
        _ => KeyAction::Pass,
    }
}

/// The keys of a multi-line field: Enter starts a new line and Ctrl+Enter submits; Up / Down / Page Up / Page Down
/// move between lines; Home / End go to the ends of the line (with Ctrl, the general keys take the ends of the text).
fn area_action(
    key: Option<Key>,
    m: Modifiers,
    buffer: &EditBuffer,
    rows: isize,
) -> Option<KeyAction> {
    if m.alt || m.platform {
        return None;
    }
    Some(match key {
        Some(Key::Enter) if m.control => KeyAction::Event(InputEvent::Submit),
        Some(Key::Enter) => KeyAction::NewLine,
        Some(Key::Home | Key::End) if !m.control => {
            let line = line_at(buffer.text(), buffer.caret());
            let to = if key == Some(Key::Home) {
                line.start
            } else {
                line.end
            };
            KeyAction::Caret {
                to,
                how: CaretMove::of(m),
            }
        }
        Some(Key::ArrowUp) if !m.control => KeyAction::Lines {
            by: -1,
            how: CaretMove::of(m),
        },
        Some(Key::ArrowDown) if !m.control => KeyAction::Lines {
            by: 1,
            how: CaretMove::of(m),
        },
        Some(Key::PageUp) if !m.control => KeyAction::Lines {
            by: -rows,
            how: CaretMove::of(m),
        },
        Some(Key::PageDown) if !m.control => KeyAction::Lines {
            by: rows,
            how: CaretMove::of(m),
        },
        _ => return None,
    })
}

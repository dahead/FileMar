//! GPUI keys and buttons as terminal input: which shortcuts stay with the window, what a key does in a focused
//! terminal (Ctrl+C copies when something is selected, else it interrupts; Ctrl+Shift+C copies; Ctrl+V,
//! Ctrl+Shift+V and Shift+Insert paste; on a Mac Cmd+C and Cmd+V do, and Ctrl is the shell's;
//! Shift+PageUp/PageDown page through the history; everything else goes to the shell). Printable text arrives through the input handler (`ime`), so input methods and dead keys work.

use super::view::PageDirection;
use crate::commands::keymap;
use filemar_core::keys::{Key, KeyboardShortcut};
use filemar_term::{self as terminal, FunctionKey, Modes, Mods, MouseButton};
use filemar_ui_base::keys::{Pressed, keyboard};
use gpui::{App, Keystroke};

/// Shortcuts that stay with the app while a terminal has the keyboard: Ctrl+Shift combinations (except copy, paste
/// and history scrolling), tab switching (Ctrl+Tab and the keys of Next tab / Previous tab, such as Ctrl+PageDown),
/// the shell toggle and closing the window. On a Mac also Cmd combinations, but not those of commands on the picked
/// items (they would act on the list out of the user's sight). Everything else goes to the shell.
pub(crate) fn reserved(ks: &Keystroke, cx: &App) -> bool {
    let m = ks.modifiers;
    let key = Key::of(ks);
    let shortcut = KeyboardShortcut::of(ks);
    let on_items = || shortcut.and_then(|s| keymap::command_for(s, cx)).is_some_and(|c| c.acts_on_items());
    (m.platform && !on_items())
        || (m.control && m.shift && !matches!(key, Some(Key::C | Key::V | Key::PageUp | Key::PageDown)))
        || (m.control && key.is_some_and(|k| k == Key::Tab || k.is_left_of_one()))
        || (m.alt && key == Some(Key::F4))
        || shortcut.is_some_and(|s| crate::commands::switches_tab(s, cx))
}

/// What a key does in a focused terminal.
pub(super) enum KeyAction {
    Copy,
    Paste,
    /// A page through the history.
    Page(PageDirection),
    /// Input for the shell.
    Send(Vec<u8>),
    /// Not the terminal's: a window shortcut (it bubbles up) or text that arrives through the input handler.
    Pass,
}

/// What key `ks` does; `has_selection`: Ctrl+C and Ctrl+Insert copy instead of reaching the shell.
pub(super) fn key_action(ks: &Keystroke, has_selection: bool, modes: &Modes, cx: &App) -> KeyAction {
    if reserved(ks, cx) {
        return KeyAction::Pass;
    }
    let m = ks.modifiers;
    let key = Key::of(ks);
    let command = m.secondary(cx) && !m.alt;
    let copies = has_selection || !keyboard().copy_interrupts();
    match key {
        Some(Key::C) if command && (m.shift || copies) => KeyAction::Copy,
        Some(Key::Insert) if m.control && !m.shift && has_selection => KeyAction::Copy,
        Some(Key::V) if command => KeyAction::Paste,
        Some(Key::Insert) if m.shift && !m.control => KeyAction::Paste,
        Some(Key::PageUp | Key::PageDown) if m.shift && !m.control && !m.alt => {
            KeyAction::Page(if key == Some(Key::PageUp) { PageDirection::Up } else { PageDirection::Down })
        }
        // Cmd is no modifier a shell knows.
        _ if m.platform => KeyAction::Pass,
        _ => {
            let mut out = Vec::new();
            if let Some(k) = map_key(ks, m) {
                terminal::encode_key(k, mods(m), modes, &mut out);
            } else if m.alt && !m.control && !keyboard().alt_types() {
                // Alt+character: ESC in front (the platform sends no text for Alt combinations).
                let text = ks.key_char.clone().unwrap_or_else(|| ks.key.clone());
                if text.chars().count() != 1 {
                    return KeyAction::Pass;
                }
                out.push(0x1b);
                out.extend_from_slice(text.as_bytes());
            } else {
                return KeyAction::Pass; // printable text: arrives through the input handler
            }
            KeyAction::Send(out)
        }
    }
}

pub(super) fn mods(m: gpui::Modifiers) -> Mods {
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
        Some(f) if f.is_function_key() => K::F(FunctionKey::new(f.function_number()?)?),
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

pub(super) fn mouse_button(b: gpui::MouseButton) -> Option<MouseButton> {
    match b {
        gpui::MouseButton::Left => Some(MouseButton::Left),
        gpui::MouseButton::Middle => Some(MouseButton::Middle),
        gpui::MouseButton::Right => Some(MouseButton::Right),
        _ => None,
    }
}

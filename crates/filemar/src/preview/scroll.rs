//! The keys that move through the pane's preview while the pane has the keyboard ([`ScrollKey`]): a line or a page
//! up and down, sideways, to the start and to the end. A text scrolls, a zoomed image pans; what does not move
//! leaves the key to the window.

use filemar_core::keys::Key;
use gpui::Keystroke;

/// A move through the preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScrollKey {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    /// To the start (the text's first line, the image's top edge).
    Home,
    /// To the end (the text's last line, the image's bottom edge).
    End,
}

impl ScrollKey {
    /// The move `keystroke` asks for; only plain keys move, with a modifier they stay shortcuts.
    pub(crate) fn of(keystroke: &Keystroke) -> Option<ScrollKey> {
        let m = keystroke.modifiers;
        if m.control || m.alt || m.shift || m.platform {
            return None;
        }
        Some(match <Key as filemar_ui_base::keys::Pressed>::of(keystroke)? {
            Key::ArrowUp => ScrollKey::Up,
            Key::ArrowDown => ScrollKey::Down,
            Key::ArrowLeft => ScrollKey::Left,
            Key::ArrowRight => ScrollKey::Right,
            Key::PageUp => ScrollKey::PageUp,
            Key::PageDown => ScrollKey::PageDown,
            Key::Home => ScrollKey::Home,
            Key::End => ScrollKey::End,
            _ => return None,
        })
    }
}

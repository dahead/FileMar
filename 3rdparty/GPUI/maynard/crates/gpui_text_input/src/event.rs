//! What a field tells its owner.

use gpui_popup_menu::Move;

/// A key a field with `forward_keys` passes on to its owner (a list under the field, such as suggestions).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForwardedKey {
    Up,
    Down,
    PageUp,
    PageDown,
    Tab,
}

impl ForwardedKey {
    /// The move of the cursor of a list under the field (suggestions); `None` for Tab.
    pub fn cursor_move(self) -> Option<Move> {
        Some(match self {
            ForwardedKey::Up => Move::Prev,
            ForwardedKey::Down => Move::Next,
            ForwardedKey::PageUp => Move::PagePrev,
            ForwardedKey::PageDown => Move::PageNext,
            ForwardedKey::Tab => return None,
        })
    }
}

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
    /// Up / Down / Page Up / Page Down / Tab while the field has the focus, with `forward_keys`.
    Key(ForwardedKey),
    /// Shift+Tab, with `forward_keys`.
    BackTab,
    /// Ctrl+V / Shift+Insert with `owner_pastes`: the owner inserts the text.
    Paste,
}

//! What a field tells its owner.

/// A key a field with `forward_keys` passes on to its owner (a list under the field, such as suggestions).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForwardedKey {
    Up,
    Down,
    PageUp,
    PageDown,
    Tab,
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

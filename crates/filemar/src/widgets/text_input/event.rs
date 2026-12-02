//! What a field tells its owner.

use filemar_ui_base::keys::Key;

#[derive(Clone, Debug)]
pub(crate) enum InputEvent {
    /// The text changed (every keystroke).
    Changed,
    /// Enter.
    Submit,
    /// Esc.
    Cancel,
    /// The field lost the keyboard focus.
    Blur,
    /// Up / Down / Page Up / Page Down / Tab while the field has the focus, with `forward_keys` (lists under a
    /// field: palette, suggestions).
    Key(Key),
    /// Shift+Tab, with `forward_keys`.
    BackTab,
    /// Ctrl+V / Shift+Insert with `owner_pastes`: the owner inserts the text.
    Paste,
}

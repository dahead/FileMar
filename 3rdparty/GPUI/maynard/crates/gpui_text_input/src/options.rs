//! How a field behaves towards its owner, set by the owner.

/// A plain record: the owner sets it through [`super::TextInput::options_mut`].
#[derive(Clone, Copy, Debug, Default)]
pub struct FieldOptions {
    /// Report Up / Down / Page Up / Page Down / Tab as [`super::InputEvent::Key`] instead of ignoring them (lists
    /// under a field, such as suggestions).
    pub forward_keys: bool,
    /// A password: shown as stars, never copied.
    pub masked: bool,
    /// Ctrl+V / Shift+Insert are reported as [`super::InputEvent::Paste`] and the owner inserts the text
    /// ([`super::TextInput::insert_pasted`]), e.g. a path field cleaning up a pasted path.
    pub owner_pastes: bool,
}

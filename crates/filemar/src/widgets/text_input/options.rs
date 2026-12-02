//! How a field behaves towards its owner, set by the owner.

/// A plain record: the owner sets it through [`super::TextInput::options_mut`].
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FieldOptions {
    /// Report Up / Down / Page Up / Page Down / Tab as [`super::InputEvent::Key`] instead of ignoring them (lists
    /// under a field: palette, suggestions).
    pub(crate) forward_keys: bool,
    /// A password: shown as stars, never copied.
    pub(crate) masked: bool,
    /// Ctrl+V / Shift+Insert are reported as [`super::InputEvent::Paste`] and the owner inserts the text
    /// ([`super::TextInput::insert_pasted`]), e.g. the address bar cleaning up a pasted path.
    pub(crate) owner_pastes: bool,
}

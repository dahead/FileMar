//! How a field behaves towards its owner, set by the owner.

use gpui::Hsla;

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
    /// The placeholder has the text's own color, only paler, instead of the host's: for a field on a ground that is
    /// not the theme's.
    pub placeholder_fades_text: bool,
}

impl FieldOptions {
    /// The placeholder's color in a field with text of the color `text`, where the host's is `hosts`.
    pub(super) fn placeholder_color(self, text: Hsla, hosts: Hsla) -> Hsla {
        const PALER: f32 = 0.65;
        if self.placeholder_fades_text {
            text.opacity(PALER)
        } else {
            hosts
        }
    }
}

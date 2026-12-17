//! A text field holding a file or folder name to rename ([`NameField`]): the name without its extension is selected
//! first, and each further F2 selects the next part of the name, the typed text staying.

use super::TextInput;
use filemar_fs::path::{NameShape, rename_selection};
use gpui::{App, AppContext as _, Entity, Window};
use gpui_popup::Layer;

/// A name being renamed: the field and whether the name has an extension to keep apart.
pub(crate) struct NameField {
    input: Entity<TextInput>,
    shape: NameShape,
}

impl NameField {
    /// A field on `layer` holding `name`, the name without its extension selected.
    pub(crate) fn new(name: String, shape: NameShape, layer: Layer, window: &mut Window, cx: &mut App) -> NameField {
        let input = cx.new(|cx| {
            let mut input = TextInput::new(window, cx).on_layer(layer);
            input.set_text(name, cx);
            let first = rename_selection(input.text(), shape, None);
            input.select(first, cx);
            input
        });
        NameField { input, shape }
    }

    pub(crate) fn input(&self) -> &Entity<TextInput> {
        &self.input
    }

    /// F2 while the name is edited: selects the next part of the name (the whole name, the caret at the end, the name
    /// without its extension again).
    pub(crate) fn next_part(&self, cx: &mut App) {
        let shape = self.shape;
        self.input.update(cx, |input, cx| {
            let next = rename_selection(input.text(), shape, Some(input.selection()));
            input.select(next, cx);
        });
    }
}

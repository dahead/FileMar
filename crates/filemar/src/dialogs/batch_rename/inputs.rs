//! The batch rename dialog's text and number fields.

use crate::widgets::TextInput;
use crate::widgets::number_field::NumberField;
use gpui::Entity;

/// The fields of the dialog (the dialog subscribes to each and keeps the options in its plan).
pub(super) struct Inputs {
    pub(super) search: Entity<TextInput>,
    pub(super) replace: Entity<TextInput>,
    pub(super) pattern: Entity<TextInput>,
    pub(super) start: Entity<NumberField>,
    pub(super) digits: Entity<NumberField>,
}

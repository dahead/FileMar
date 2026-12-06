//! The saved search dialog's text and number fields.

use super::choices::PeriodCount;
use crate::widgets::TextInput;
use crate::widgets::number_field::NumberField;
use gpui::Entity;

/// The fields of the dialog (built and subscribed to by the dialog).
pub(super) struct Inputs {
    pub(super) name: Entity<TextInput>,
    pub(super) folder: Entity<TextInput>,
    pub(super) name_pattern: Entity<TextInput>,
    pub(super) extensions: Entity<TextInput>,
    pub(super) content: Entity<TextInput>,
    pub(super) min_size: Entity<TextInput>,
    pub(super) max_size: Entity<TextInput>,
    /// The count of a relative date range.
    pub(super) count: Entity<NumberField<PeriodCount>>,
    pub(super) from: Entity<TextInput>,
    pub(super) to: Entity<TextInput>,
}

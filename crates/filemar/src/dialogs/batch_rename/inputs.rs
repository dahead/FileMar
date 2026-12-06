//! The batch rename dialog's text and number fields, and the numbers of its counter.

use crate::widgets::TextInput;
use crate::widgets::bounded::Bounded;
use crate::widgets::number_field::NumberField;
use gpui::Entity;

/// The fields of the dialog (the dialog subscribes to each and keeps the options in its plan).
pub(super) struct Inputs {
    pub(super) search: Entity<TextInput>,
    pub(super) replace: Entity<TextInput>,
    pub(super) pattern: Entity<TextInput>,
    pub(super) start: Entity<NumberField<CounterStart>>,
    pub(super) digits: Entity<NumberField<CounterDigits>>,
}

/// The first number of the counter (`{n}`), 0–1,000,000.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CounterStart(pub(super) u32);

impl Bounded for CounterStart {
    const MIN: i64 = 0;
    const MAX: i64 = 1_000_000;

    fn from_number(n: i64) -> Self {
        CounterStart(n as u32)
    }

    fn number(self) -> i64 {
        i64::from(self.0)
    }
}

/// How many digits the counter has at least (zero-padded), 1–10.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CounterDigits(pub(super) u8);

impl Bounded for CounterDigits {
    const MIN: i64 = 1;
    const MAX: i64 = 10;

    fn from_number(n: i64) -> Self {
        CounterDigits(n as u8)
    }

    fn number(self) -> i64 {
        i64::from(self.0)
    }
}

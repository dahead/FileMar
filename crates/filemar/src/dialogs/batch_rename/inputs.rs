//! The batch rename dialog's text and number fields: two per replacement rule, the pattern and the counter.

use crate::widgets::TextInput;
use crate::widgets::bounded::Bounded;
use crate::widgets::number_field::NumberField;
use filemar_fs::rename::Digits;
use gpui::{Entity, Subscription};

/// A replacement rule's row while the dialog is open; it keeps its id when rules are added, removed or moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RuleId(pub(super) u64);

/// The text fields of one replacement rule, in the order of the recipe's rules.
pub(super) struct RuleFields {
    pub(super) id: RuleId,
    pub(super) search: Entity<TextInput>,
    pub(super) replace: Entity<TextInput>,
    pub(super) _subs: [Subscription; 2],
}

/// The fields of the dialog (the dialog subscribes to each and keeps the recipe in its plan).
pub(super) struct Inputs {
    /// One per rule of the recipe, in the same order.
    pub(super) rules: Vec<RuleFields>,
    pub(super) pattern: Entity<TextInput>,
    pub(super) start: Entity<NumberField<CounterStart>>,
    pub(super) digits: Entity<NumberField<Digits>>,
}

impl Inputs {
    /// Where the rule `id` is.
    pub(super) fn rule_index(&self, id: RuleId) -> Option<usize> {
        self.rules.iter().position(|r| r.id == id)
    }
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

impl Bounded for Digits {
    const MIN: i64 = Digits::MIN as i64;
    const MAX: i64 = Digits::MAX as i64;

    fn from_number(n: i64) -> Self {
        u8::try_from(n).ok().and_then(Digits::new).unwrap_or_default()
    }

    fn number(self) -> i64 {
        i64::from(self.get())
    }
}

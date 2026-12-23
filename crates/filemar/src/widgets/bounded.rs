//! Whole numbers the slider and the number field edit: each is a type of its own (an icon size, a row count, a
//! number of periods) that knows its range, the step between the values offered and how it reads with its unit.
//! The widgets work on the type and hand it back; the number inside is only touched here and in the type's own
//! conversion.

/// A value with a range of whole numbers, edited by a slider or a number field.
pub(crate) trait Bounded: Copy + PartialEq + 'static {
    /// The smallest value.
    const MIN: i64;
    /// The largest value.
    const MAX: i64;
    /// The distance between the values offered from [`Bounded::MIN`] on (the slider snaps to it, keys step by it).
    const STEP: i64 = 1;

    /// The value of number `n`, which lies in the range and on a step.
    fn from_number(n: i64) -> Self;

    /// The value's number.
    fn number(self) -> i64;

    /// The value as the user reads it, with its unit where it has one ("3 rows", formatted with `tn!`).
    fn text(self) -> String {
        self.number().to_string()
    }

    /// The value nearest to number `n` on a step inside the range.
    fn snapped(n: i64) -> Self {
        let step = Self::STEP.max(1);
        let steps = ((n - Self::MIN) as f64 / step as f64).round() as i64;
        Self::from_number((Self::MIN + steps * step).clamp(Self::MIN, Self::MAX))
    }

    /// The value `steps` steps away (negative: smaller), kept inside the range.
    fn stepped(self, steps: i64) -> Self {
        Self::snapped(self.number().saturating_add(steps.saturating_mul(Self::STEP.max(1))))
    }

    /// Whether a typed number is one of the values (inside the range).
    fn holds(n: i64) -> bool {
        (Self::MIN..=Self::MAX).contains(&n)
    }
}

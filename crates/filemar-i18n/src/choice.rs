//! Values the user picks one of (a theme, a sort key, a crosshair color): a closed set, each value named by a
//! message id. Settings rows, drop-downs and radio groups list [`Choice::ALL`] and word each value with
//! [`Choice::label`], so no table of values and labels is written beside the type.

/// A type whose values are offered for choosing.
pub trait Choice: Copy + PartialEq + 'static {
    /// The values offered, in the order shown (a value only chosen elsewhere, like sorting by the compare marks, is
    /// left out).
    const ALL: &'static [Self];

    /// The value's name: a message id, translated with [`crate::t`].
    fn label(self) -> &'static str;
}

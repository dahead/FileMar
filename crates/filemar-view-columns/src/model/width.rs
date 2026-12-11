//! The width of a column.

/// The width every column of the strip has, in points.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub(crate) struct ColumnWidth(f32);

impl ColumnWidth {
    /// The width the view starts with.
    pub(crate) const STANDARD: ColumnWidth = ColumnWidth(220.0);

    pub(crate) fn as_points(self) -> f32 {
        self.0
    }
}

impl Default for ColumnWidth {
    fn default() -> Self {
        Self::STANDARD
    }
}

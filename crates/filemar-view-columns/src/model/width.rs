//! The width of a column.

use serde::{Deserialize, Serialize};

/// The width every column of the strip has, in points, within [`ColumnWidth::MIN`] and [`ColumnWidth::MAX`].
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct ColumnWidth(f32);

impl ColumnWidth {
    pub(crate) const MIN: f32 = 160.0;
    pub(crate) const MAX: f32 = 480.0;
    /// The width the view starts with.
    pub(crate) const STANDARD: ColumnWidth = ColumnWidth(220.0);
    /// The widths the settings page offers.
    pub(crate) const STEPS: [ColumnWidth; 9] = [
        ColumnWidth(160.0),
        ColumnWidth(180.0),
        ColumnWidth(200.0),
        ColumnWidth(220.0),
        ColumnWidth(260.0),
        ColumnWidth(300.0),
        ColumnWidth(360.0),
        ColumnWidth(420.0),
        ColumnWidth(480.0),
    ];

    /// A column `points` wide, brought into the limits (whole points).
    pub(crate) fn points(points: f32) -> ColumnWidth {
        ColumnWidth(points.round().clamp(Self::MIN, Self::MAX))
    }

    pub(crate) fn as_points(self) -> f32 {
        self.0
    }
}

impl Default for ColumnWidth {
    fn default() -> Self {
        Self::STANDARD
    }
}

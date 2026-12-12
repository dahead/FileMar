//! The width of a column ([`ColumnWidth`]), and the widths the user gave the columns of single folders
//! ([`FolderWidths`]).

use filemar_fs::path::{LocalPath, PathCase};
use serde::{Deserialize, Serialize};

/// The width of a column of the strip, in points, within [`ColumnWidth::MIN`] and [`ColumnWidth::MAX`].
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct ColumnWidth(f32);

impl ColumnWidth {
    pub(crate) const MIN: f32 = 160.0;
    pub(crate) const MAX: f32 = 480.0;
    /// The width a column has before the user chose another one.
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

/// A folder and the width the user gave its column.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct FolderWidth {
    folder: LocalPath,
    width: ColumnWidth,
}

/// The widths the user gave the columns of single folders (dragging a column's divider, or fitting the column to
/// its names), the one given longest ago first. At most [`FolderWidths::KEPT`] are kept, the oldest dropped first;
/// a folder without one has the standard width of the settings.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct FolderWidths(Vec<FolderWidth>);

impl FolderWidths {
    /// How many folders keep a width of their own.
    const KEPT: usize = 200;

    /// The width given to the column of `folder`, within the limits (a file another version wrote may hold any
    /// width), with paths compared as `case` says.
    pub(crate) fn of(&self, folder: &LocalPath, case: PathCase) -> Option<ColumnWidth> {
        let own = self.0.iter().find(|own| own.folder.same(folder, case))?;
        Some(ColumnWidth::points(own.width.as_points()))
    }

    /// Gives the column of `folder` the width `width`; `standard`, the width of a folder without one of its own,
    /// takes the folder's own width away instead.
    pub(crate) fn give(&mut self, folder: LocalPath, width: ColumnWidth, standard: ColumnWidth, case: PathCase) {
        self.0.retain(|own| !own.folder.same(&folder, case));
        if width != standard {
            self.0.push(FolderWidth { folder, width });
            let over = self.0.len().saturating_sub(Self::KEPT);
            self.0.drain(..over);
        }
    }
}

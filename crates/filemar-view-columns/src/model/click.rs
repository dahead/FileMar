//! How a side column changes the tab's folder, and the view's section of the settings: that click, the standard
//! width of a column and the widths of single folders' columns.

use super::{ColumnWidth, FolderWidths};
use filemar_fs::path::{LocalPath, PathCase};
use filemar_i18n::{Choice, tr_mark};
use serde::{Deserialize, Serialize};

/// The click that makes a side column change the tab's folder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum SideClick {
    /// A single click, as in the Finder.
    #[default]
    Single,
    /// Only a double click; a single click on a side column only picks the item.
    Double,
}

impl Choice for SideClick {
    const ALL: &'static [SideClick] = &[SideClick::Single, SideClick::Double];

    fn label(self) -> &'static str {
        match self {
            SideClick::Single => tr_mark!("columns.click_single"),
            SideClick::Double => tr_mark!("columns.click_double"),
        }
    }
}

/// The view's section of the settings.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct ColumnsSection {
    pub(crate) side_click: SideClick,
    /// The standard width: the width of a column whose folder has none of its own.
    width: ColumnWidth,
    /// The widths the user gave the columns of single folders.
    widths: FolderWidths,
}

impl ColumnsSection {
    /// The standard width, within its limits (a file another version wrote may hold any width).
    pub(crate) fn width(&self) -> ColumnWidth {
        ColumnWidth::points(self.width.as_points())
    }

    pub(crate) fn set_width(&mut self, width: ColumnWidth) {
        self.width = width;
    }

    /// The width of the column of `folder`: its own, else the standard width (also for `None`, a column that
    /// shows no folder on this computer).
    pub(crate) fn width_of(&self, folder: Option<&LocalPath>, case: PathCase) -> ColumnWidth {
        folder.and_then(|folder| self.widths.of(folder, case)).unwrap_or(self.width())
    }

    /// Whether the column of `folder` has a width of its own.
    pub(crate) fn has_own_width(&self, folder: &LocalPath, case: PathCase) -> bool {
        self.widths.of(folder, case).is_some()
    }

    /// Takes every folder's own width away: each column has the standard width again.
    pub(crate) fn forget_widths(&mut self) {
        self.widths = FolderWidths::default();
    }

    /// Gives the column of `folder` a width of its own; the standard width takes it away again.
    pub(crate) fn give_width(&mut self, folder: LocalPath, width: ColumnWidth, case: PathCase) {
        let standard = self.width();
        self.widths.give(folder, width, standard, case);
    }
}

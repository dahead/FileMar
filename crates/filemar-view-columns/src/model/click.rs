//! How a side column changes the tab's folder, and the view's section of the settings.

use super::ColumnWidth;
use filemar_i18n::{Choice, tr_mark};
use serde::{Deserialize, Serialize};

/// The click that makes a side column change the tab's folder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum SideClick {
    /// A single click, as in the Finder.
    #[default]
    Single,
    /// Only a double click; a single click on a side column does nothing.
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
    width: ColumnWidth,
}

impl ColumnsSection {
    /// The width of every column, within its limits (a file another version wrote may hold any width).
    pub(crate) fn width(&self) -> ColumnWidth {
        ColumnWidth::points(self.width.as_points())
    }

    pub(crate) fn set_width(&mut self, width: ColumnWidth) {
        self.width = width;
    }
}

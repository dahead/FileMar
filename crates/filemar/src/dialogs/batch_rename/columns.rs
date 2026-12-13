//! The columns of the batch rename preview: a check box, the old name, the new name and the status. The old and new
//! name have the widths the user dragged their right borders to (a double click gives the default back); the status
//! takes the rest. The window keeps the widths while it is open, like the dialog's size.

use gpui::{Pixels, Point};

/// The width of the check box column.
pub(super) const CHECK_WIDTH: f32 = 30.0;

/// The narrowest a dragged column gets.
const MIN_WIDTH: f32 = 80.0;

/// A column whose right border can be dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SizedColumn {
    OldName,
    NewName,
}

impl SizedColumn {
    fn default_width(self) -> f32 {
        match self {
            SizedColumn::OldName | SizedColumn::NewName => 320.0,
        }
    }

    /// A key for element ids.
    pub(super) fn ix(self) -> usize {
        self as usize
    }
}

/// The widths of the sized columns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ColumnWidths {
    old_name: f32,
    new_name: f32,
}

impl Default for ColumnWidths {
    fn default() -> Self {
        ColumnWidths { old_name: SizedColumn::OldName.default_width(), new_name: SizedColumn::NewName.default_width() }
    }
}

impl ColumnWidths {
    pub(super) fn width(self, column: SizedColumn) -> f32 {
        match column {
            SizedColumn::OldName => self.old_name,
            SizedColumn::NewName => self.new_name,
        }
    }

    fn set(&mut self, column: SizedColumn, width: f32) {
        let width = width.max(MIN_WIDTH);
        match column {
            SizedColumn::OldName => self.old_name = width,
            SizedColumn::NewName => self.new_name = width,
        }
    }

    /// A double click on the border of `column`.
    pub(super) fn reset(&mut self, column: SizedColumn) {
        self.set(column, column.default_width());
    }
}

/// A drag at the right border of a column: where it began and the column's width then.
#[derive(Clone, Copy, Debug)]
pub(super) struct ColumnDrag {
    column: SizedColumn,
    from: Pixels,
    start: f32,
}

impl ColumnDrag {
    pub(super) fn new(column: SizedColumn, from: Point<Pixels>, widths: ColumnWidths) -> ColumnDrag {
        ColumnDrag { column, from: from.x, start: widths.width(column) }
    }

    /// Gives the column the width it has with the pointer at `at`.
    pub(super) fn apply(&self, at: Point<Pixels>, widths: &mut ColumnWidths) {
        widths.set(self.column, self.start + f32::from(at.x - self.from));
    }
}

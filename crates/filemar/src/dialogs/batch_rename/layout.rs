//! The batch rename dialog's size (dragged at the grip or maximized, both ways of a [`DialogSize`]) and the widths of
//! its preview columns. The window keeps both while it is open.

use super::columns::{ColumnDrag, ColumnWidths, SizedColumn};
use crate::widgets::dialog_size::{DialogSize, Resize};
use gpui::{Pixels, Point, size};

/// How large the dialog is and how wide its preview columns are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DialogLayout {
    size: DialogSize,
    columns: ColumnWidths,
}

impl Default for DialogLayout {
    fn default() -> Self {
        Self { size: DialogSize::both(size(980.0, 760.0), size(640.0, 480.0)), columns: ColumnWidths::default() }
    }
}

impl DialogLayout {
    pub(super) fn size(self) -> DialogSize {
        self.size
    }

    pub(super) fn toggle_maximized(&mut self) {
        self.size.toggle_maximized();
    }

    pub(super) fn columns(self) -> ColumnWidths {
        self.columns
    }

    /// A double click on the right border of `column`: its default width again.
    pub(super) fn reset_column(&mut self, column: SizedColumn) {
        self.columns.reset(column);
    }

    /// Follows a drag with the pointer at `at`.
    pub(super) fn drag_to(&mut self, drag: LayoutDrag, at: Point<Pixels>) {
        match drag {
            LayoutDrag::Grip(resize) => self.size.resize_to(resize, at),
            LayoutDrag::Column(drag) => drag.apply(at, &mut self.columns),
        }
    }
}

/// What a drag in the dialog changes: its size (the grip) or a column's width (its right border).
#[derive(Clone, Copy, Debug)]
pub(super) enum LayoutDrag {
    Grip(Resize),
    Column(ColumnDrag),
}

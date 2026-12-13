//! The batch rename dialog's size: dragged at the grip in its bottom right corner, or maximized to the whole window
//! (the button beside the X, or a double click on the title), and the widths of its preview columns. The window
//! keeps both while it is open.

use super::columns::{ColumnDrag, ColumnWidths, SizedColumn};
use crate::widgets::modal::BACKDROP_PADDING;
use gpui::{Pixels, Point, Size, size};

/// The smallest size the grip leaves (the window may still be smaller).
const MIN: Size<f32> = Size { width: 640.0, height: 480.0 };

/// How large the dialog is and how wide its preview columns are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DialogLayout {
    /// As last dragged (shown smaller when the window is smaller).
    size: Size<f32>,
    maximized: bool,
    columns: ColumnWidths,
}

impl Default for DialogLayout {
    fn default() -> Self {
        Self { size: size(980.0, 760.0), maximized: false, columns: ColumnWidths::default() }
    }
}

impl DialogLayout {
    /// The size the dialog has in a window of `viewport`.
    pub(super) fn shown(self, viewport: Size<Pixels>) -> Size<f32> {
        let room = size(
            (f32::from(viewport.width) - 2.0 * BACKDROP_PADDING).max(0.0),
            (f32::from(viewport.height) - 2.0 * BACKDROP_PADDING).max(0.0),
        );
        if self.maximized { room } else { size(self.size.width.min(room.width), self.size.height.min(room.height)) }
    }

    pub(super) fn maximized(self) -> bool {
        self.maximized
    }

    pub(super) fn toggle_maximized(&mut self) {
        self.maximized = !self.maximized;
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
            LayoutDrag::Grip(resize) => self.size = resize.size_at(at),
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

/// A drag at the grip: where it began and the size shown then.
#[derive(Clone, Copy, Debug)]
pub(super) struct Resize {
    from: Point<Pixels>,
    start: Size<f32>,
}

impl Resize {
    pub(super) fn new(from: Point<Pixels>, start: Size<f32>) -> Resize {
        Resize { from, start }
    }

    /// The size with the pointer at `at`. The dialog stays centered, so it grows by twice the way of the pointer and
    /// the corner stays under it.
    fn size_at(&self, at: Point<Pixels>) -> Size<f32> {
        let dx = f32::from(at.x - self.from.x);
        let dy = f32::from(at.y - self.from.y);
        size((self.start.width + 2.0 * dx).max(MIN.width), (self.start.height + 2.0 * dy).max(MIN.height))
    }
}

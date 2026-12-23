//! The state of a field of one paragraph ([`super::TextInput::paragraph`]): its text as it was last painted, wrapped at
//! the field's width, and the column Up / Down aim at.

use super::buffer::EditBuffer;
use super::painted::Painted;
use gpui::{Bounds, Pixels, Point, WrappedLine, point, px};
use std::ops::Range;

#[derive(Default)]
pub(super) struct Paragraph {
    /// None before the first paint.
    line: Option<Box<WrappedLine>>,
    /// The height of one of its rows.
    row: Pixels,
    /// Where Up / Down aim, from the field's left edge: kept over several moves in a row.
    goal_x: Option<Pixels>,
}

impl Paragraph {
    /// The field painted `line` in rows of the height `row`.
    pub(super) fn record(&mut self, line: WrappedLine, row: Pixels) {
        self.line = Some(Box::new(line));
        self.row = row;
    }

    /// The caret moved or the text changed: Up / Down aim at the new column.
    pub(super) fn forget_goal(&mut self) {
        self.goal_x = None;
    }

    pub(super) fn set_goal(&mut self, x: Pixels) {
        self.goal_x = Some(x);
    }

    /// Where a move by `by` rows from the caret lands, with the column it aims at; none where the paragraph ends, as
    /// the key leads out of the field then.
    pub(super) fn row_move(&self, buffer: &EditBuffer, by: isize) -> Option<(usize, Pixels)> {
        let line = self.line.as_ref()?;
        let caret = line.position_for_index(buffer.caret(), self.row)?;
        let goal = self.goal_x.unwrap_or(caret.x);
        let y = caret.y + self.row * (by as f32 + 0.5);
        if y < px(0.) || y > line.size(self.row).height {
            return None;
        }
        Some((self.closest(buffer, point(goal, y)), goal))
    }

    /// The text offset closest to `at`, from the field's upper left corner.
    fn closest(&self, buffer: &EditBuffer, at: Point<Pixels>) -> usize {
        // An empty field shows its placeholder.
        if buffer.text().is_empty() {
            return 0;
        }
        let Some(line) = &self.line else { return 0 };
        let index = line
            .closest_index_for_position(at, self.row)
            .unwrap_or_else(|edge| edge);
        buffer.char_floor(index.min(buffer.text().len()))
    }

    /// The text offset under the pointer.
    pub(super) fn index_at(
        &self,
        buffer: &EditBuffer,
        painted: &Painted,
        position: Point<Pixels>,
    ) -> usize {
        painted
            .bounds()
            .map_or(0, |bounds| self.closest(buffer, position - bounds.origin))
    }

    /// Where `range` (bytes) is drawn, for the input method's candidate window: its part on the first row it touches.
    pub(super) fn bounds_for(
        &self,
        painted: &Painted,
        range: Range<usize>,
    ) -> Option<Bounds<Pixels>> {
        let origin = painted.bounds()?.origin;
        let line = self.line.as_ref()?;
        let start = line.position_for_index(range.start, self.row)?;
        let end = line.position_for_index(range.end, self.row)?;
        let right = if end.y == start.y {
            end.x
        } else {
            line.width()
        };
        Some(Bounds::from_corners(
            origin + start,
            origin + point(right.max(start.x), start.y + self.row),
        ))
    }
}

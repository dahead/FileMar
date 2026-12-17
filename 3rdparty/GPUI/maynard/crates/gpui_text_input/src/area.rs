//! The state of a multi-line field ([`super::TextInput::multiline`]): its visible rows, the vertical scroll, the
//! column Up / Down aim at, and what was last scrolled into view. Moves by lines and the pointer shape the one line
//! they need, so no layout of an older frame is used.

use super::buffer::EditBuffer;
use super::lines::{line_at, line_range, row_of};
use super::painted::Painted;
use gpui::{Bounds, Pixels, Point, ScrollHandle, ShapedLine, SharedString, TextRun, Window, point};
use std::ops::Range;

/// `text` (one line) shaped in the window's text style.
pub(super) fn shape(text: &str, runs: &[TextRun], window: &Window) -> ShapedLine {
    let size = window.text_style().font_size.to_pixels(window.rem_size());
    window
        .text_system()
        .shape_line(SharedString::from(text.to_owned()), size, runs, None)
}

/// `text` shaped for measuring (keys, pointer, input method).
fn measure(text: &str, window: &Window) -> ShapedLine {
    let style = window.text_style();
    let run = TextRun {
        len: text.len(),
        font: style.font(),
        color: style.color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    shape(text, &[run], window)
}

pub(super) struct Area {
    /// Lines shown without scrolling (the field's height).
    rows: usize,
    scroll: ScrollHandle,
    /// Where Up / Down aim, from the line's start: kept over several moves in a row, like editors do.
    goal_x: Option<Pixels>,
    /// What was last scrolled into view (nothing yet in a new field): only a moved caret or a changed text
    /// scrolls the field, so the mouse wheel is free to look elsewhere.
    revealed: Option<Revealed>,
}

/// The caret and the text's length as they were when the caret was scrolled into view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Revealed {
    pub(super) caret: usize,
    pub(super) len: usize,
}

impl Area {
    pub(super) fn new(rows: usize) -> Area {
        Area {
            rows: rows.max(1),
            scroll: ScrollHandle::new(),
            goal_x: None,
            revealed: None,
        }
    }

    pub(super) fn rows(&self) -> usize {
        self.rows
    }

    pub(super) fn scroll(&self) -> &ScrollHandle {
        &self.scroll
    }

    /// The caret moved or the text changed: Up / Down aim at the new column.
    pub(super) fn forget_goal(&mut self) {
        self.goal_x = None;
    }

    pub(super) fn set_goal(&mut self, x: Pixels) {
        self.goal_x = Some(x);
    }

    /// What was last scrolled into view.
    pub(super) fn revealed(&self) -> Option<Revealed> {
        self.revealed
    }

    pub(super) fn set_revealed(&mut self, revealed: Revealed) {
        self.revealed = Some(revealed);
    }

    /// Where a move by `by` lines from the caret lands, aiming at the column the caret had before the first move;
    /// with that column (the goal of the next move).
    pub(super) fn line_move(
        &self,
        buffer: &EditBuffer,
        by: isize,
        window: &Window,
    ) -> (usize, Pixels) {
        let text = buffer.text();
        let c = buffer.caret();
        let row = row_of(text, c);
        let last = row_of(text, text.len());
        let goal = match self.goal_x {
            Some(x) => x,
            None => {
                let line = line_at(text, c);
                measure(&text[line.clone()], window).x_for_index(c - line.start)
            }
        };
        let to = if by < 0 && row == 0 {
            0
        } else if by > 0 && row == last {
            text.len()
        } else {
            let range = line_range(text, row.saturating_add_signed(by).min(last));
            let line = measure(&text[range.clone()], window);
            buffer.char_floor(range.start + line.closest_index_for_x(goal))
        };
        (to, goal)
    }

    /// The text offset under the pointer.
    pub(super) fn index_at(
        &self,
        buffer: &EditBuffer,
        painted: &Painted,
        position: Point<Pixels>,
        window: &Window,
    ) -> usize {
        let Some(bounds) = painted.bounds() else {
            return 0;
        };
        let text = buffer.text();
        let row = (f32::from(position.y - bounds.top()) / f32::from(window.line_height()))
            .floor()
            .max(0.0);
        let range = line_range(text, row as usize);
        let line = measure(&text[range.clone()], window);
        buffer.char_floor(
            range.start + line.closest_index_for_x(position.x - bounds.left() + painted.scroll_x()),
        )
    }

    /// Where `range` (bytes) is drawn, for the input method's candidate window: its part on the first line it
    /// touches.
    pub(super) fn bounds_for(
        &self,
        buffer: &EditBuffer,
        painted: &Painted,
        range: Range<usize>,
        window: &Window,
    ) -> Option<Bounds<Pixels>> {
        let bounds = painted.bounds()?;
        let text = buffer.text();
        let lh = window.line_height();
        let line = line_at(text, range.start);
        let shaped = measure(&text[line.clone()], window);
        let left = bounds.left() - painted.scroll_x();
        let top = bounds.top() + lh * row_of(text, range.start) as f32;
        let end = range.end.min(line.end);
        Some(Bounds::from_corners(
            point(left + shaped.x_for_index(range.start - line.start), top),
            point(left + shaped.x_for_index(end - line.start), top + lh),
        ))
    }
}

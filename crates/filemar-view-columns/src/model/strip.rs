//! The strip of columns: where each column lies in the view and how far the strip is scrolled sideways.

use super::{ColumnId, ColumnWidth};
use filemar_ui_base::geom::{Rect, V2, v2};

/// The geometry of the strip in one frame: `columns` columns of one width side by side from the view's left edge,
/// scrolled sideways by `scroll` (never past its ends).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Strip {
    area: Rect,
    width: f32,
    columns: usize,
    scroll: f32,
}

/// What of the strip lies under a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StripHit {
    /// Row `row` of column `column`.
    Row { column: ColumnId, row: usize },
    /// Column `column`, beside its rows.
    Column(ColumnId),
    /// The free ground beside the columns, or outside the view.
    Outside,
}

impl Strip {
    /// The strip of `columns` columns `width` wide in the view `area` (a view narrower than a column has columns
    /// as wide as itself), scrolled by `scroll`, brought into its range.
    pub(crate) fn new(area: Rect, width: ColumnWidth, columns: usize, scroll: f32) -> Strip {
        let width = width.as_points().min(area.width()).max(1.0);
        let mut strip = Strip { area, width, columns, scroll: 0.0 };
        strip.scroll = scroll.clamp(0.0, strip.max_scroll());
        strip
    }

    /// The strip at rest while column `active` is the shown folder's ([`Self::rest`]).
    pub(crate) fn resting(area: Rect, width: ColumnWidth, columns: usize, active: ColumnId) -> Strip {
        let strip = Strip::new(area, width, columns, 0.0);
        Strip { scroll: strip.rest(active), ..strip }
    }

    /// The farthest the strip scrolls: its right end at the view's right edge.
    pub(crate) fn max_scroll(&self) -> f32 {
        (self.columns as f32 * self.width - self.area.width()).max(0.0)
    }

    /// Where the strip rests while column `active` is the shown folder's: at its right end, so the columns after
    /// `active` are in view, but never so far that `active` starts left of the view.
    pub(crate) fn rest(&self, active: ColumnId) -> f32 {
        self.max_scroll().min(active.position() as f32 * self.width)
    }

    /// Column `id` in window coordinates (it may lie outside the view).
    pub(crate) fn column(&self, id: ColumnId) -> Rect {
        let left = self.area.left() + id.position() as f32 * self.width - self.scroll;
        Rect::from_min_size(v2(left, self.area.top()), v2(self.width, self.area.height()))
    }

    pub(crate) fn scroll(&self) -> f32 {
        self.scroll
    }

    /// The column under window point `p`.
    pub(crate) fn column_at(&self, p: V2) -> Option<ColumnId> {
        if !self.area.contains(p) {
            return None;
        }
        let at = ((p.x - self.area.left() + self.scroll) / self.width).floor();
        (at >= 0.0 && (at as usize) < self.columns).then(|| ColumnId::new(at as usize))
    }

    /// What lies under window point `p`; `row_at` tells the row of a column under it.
    pub(crate) fn hit(&self, p: V2, row_at: impl FnOnce(ColumnId) -> Option<usize>) -> StripHit {
        match self.column_at(p) {
            Some(column) => row_at(column).map_or(StripHit::Column(column), |row| StripHit::Row { column, row }),
            None => StripHit::Outside,
        }
    }

    /// Whether any of column `id` is in view.
    pub(crate) fn shows(&self, id: ColumnId) -> bool {
        self.column(id).intersects(self.area)
    }
}

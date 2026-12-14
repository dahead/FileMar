//! The strip of columns: where each column lies in the view and how far the strip is scrolled sideways.

use super::{ColumnId, ColumnWidth};
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_view::layout::GroupIx;

/// The geometry of the strip in one frame: the columns side by side from the view's left edge, each as wide as
/// its folder has it, scrolled sideways by `scroll`.
#[derive(Clone, Debug)]
pub(crate) struct Strip {
    area: Rect,
    /// Each column's right edge, measured from the strip's left end.
    edges: Vec<f32>,
    scroll: f32,
}

/// What of the strip lies under a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StripHit {
    /// The line at the right edge of column `column`, which changes that column's width when dragged.
    Divider(ColumnId),
    /// Row `row` of column `column`.
    Row { column: ColumnId, row: usize },
    /// The button in the head of group `group` of column `column` that collapses the group or shows it again.
    Fold { column: ColumnId, group: GroupIx },
    /// Column `column`, beside its rows.
    Column(ColumnId),
    /// The free ground beside the columns, or outside the view.
    Outside,
}

/// What of a side column is under the pointer: a row, or the fold button of a group's head.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SideSpot {
    Row(usize),
    Fold(GroupIx),
}

impl Strip {
    /// The strip of columns as wide as `widths` says, from the left, in the view `area` (in a view narrower than
    /// a column that column is as wide as the view), scrolled by `scroll`. On its way to where it rests the strip
    /// may be scrolled past its right end.
    pub(crate) fn new(area: Rect, widths: impl IntoIterator<Item = ColumnWidth>, scroll: f32) -> Strip {
        let mut right = 0.0;
        let edges = widths.into_iter().map(|width| {
            right += width.as_points().min(area.width()).max(1.0);
            right
        });
        Strip { area, edges: edges.collect(), scroll: scroll.max(0.0) }
    }

    /// The strip at rest while column `active` is the shown folder's ([`Self::rest`]).
    pub(crate) fn resting(area: Rect, widths: impl IntoIterator<Item = ColumnWidth>, active: ColumnId) -> Strip {
        let strip = Strip::new(area, widths, 0.0);
        Strip { scroll: strip.rest(active), ..strip }
    }

    /// Where column `id` starts, measured from the strip's left end (a column after the last one: the strip's
    /// right end).
    fn left(&self, id: ColumnId) -> f32 {
        let before = id.position().min(self.edges.len());
        before.checked_sub(1).map_or(0.0, |last| self.edges[last])
    }

    /// Where column `id` ends, measured from the strip's left end.
    fn right(&self, id: ColumnId) -> f32 {
        self.edges.get(id.position()).or(self.edges.last()).copied().unwrap_or(0.0)
    }

    /// The farthest the strip scrolls: its right end at the view's right edge.
    pub(crate) fn max_scroll(&self) -> f32 {
        (self.edges.last().copied().unwrap_or(0.0) - self.area.width()).max(0.0)
    }

    /// Where the strip rests while column `active` is the shown folder's: at its right end, so the columns after
    /// `active` are in view, but never so far that `active` starts left of the view.
    pub(crate) fn rest(&self, active: ColumnId) -> f32 {
        self.max_scroll().min(self.left(active))
    }

    /// Column `id` in window coordinates (it may lie outside the view).
    pub(crate) fn column(&self, id: ColumnId) -> Rect {
        let (left, right) = (self.left(id), self.right(id));
        let min = v2(self.area.left() + left - self.scroll, self.area.top());
        Rect::from_min_size(min, v2(right - left, self.area.height()))
    }

    pub(crate) fn scroll(&self) -> f32 {
        self.scroll
    }

    /// The column under window point `p`.
    pub(crate) fn column_at(&self, p: V2) -> Option<ColumnId> {
        let x = p.x - self.area.left() + self.scroll;
        if !self.area.contains(p) || x < 0.0 {
            return None;
        }
        self.edges.iter().position(|&edge| x < edge).map(ColumnId::new)
    }

    /// The column whose right edge is within `grip` of window point `p`.
    pub(crate) fn divider_at(&self, p: V2, grip: f32) -> Option<ColumnId> {
        if !self.area.contains(p) {
            return None;
        }
        let x = p.x - self.area.left() + self.scroll;
        self.edges.iter().position(|&edge| (x - edge).abs() <= grip).map(ColumnId::new)
    }

    /// The width of column `divider` that puts its right edge at window x `x`, the strip scrolled as it is.
    pub(crate) fn width_for(&self, divider: ColumnId, x: f32) -> ColumnWidth {
        ColumnWidth::points(x - self.column(divider).left())
    }

    /// What lies under window point `p`, the dividers left aside; `row_at` tells the row of a column under it.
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

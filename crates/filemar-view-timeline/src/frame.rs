//! Where the timeline's parts lie on screen: the frame of the axis, how a tower stands, the segments' and towers'
//! places, and what lies under the pointer.

use super::Timeline;
use crate::model::{ColumnIx, SkyPos, Span, Stretch, TowerIx, When};
use crate::theme as tm;
use filemar_ui_base::axis::{Axis, Orientation};
use filemar_ui_base::geom::{Rect, V2, v2};

/// What lies under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Hit {
    /// A segment: its position in the skyline's order.
    Segment(SkyPos),
    /// A label of the axis: what it names.
    Label(Stretch),
    /// The dots of the jump over empty units before tower `.0`.
    Gap(TowerIx),
    /// The fade of a cut column (or the mark above it), and its highest segment still seen (what a press takes).
    Cut { column: ColumnIx, pos: SkyPos },
}

impl Hit {
    /// The segment a press on it takes.
    pub(super) fn segment(self) -> Option<SkyPos> {
        match self {
            Hit::Segment(pos) | Hit::Cut { pos, .. } => Some(pos),
            Hit::Label(..) | Hit::Gap(_) => None,
        }
    }
}

/// A stretch along one direction of the frame, from `lo` to `hi`: lane positions along the axis, or pixels away
/// from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Reach {
    pub(super) lo: f32,
    pub(super) hi: f32,
}

/// Where the skyline lies in the view: `u` runs along the axis (lane positions, 0 at the first tower), `v` away
/// from it (positive: up into the sky, or right in the vertical view; negative: the ground with the labels).
#[derive(Clone, Copy, Default)]
pub(super) struct Frame {
    pub(super) area: Rect,
    pub(super) orientation: Orientation,
    /// Screen coordinate across the axis where the axis lies.
    pub(super) axis: f32,
    /// Screen coordinate along the axis of lane position 0.
    pub(super) zero: f32,
    /// Room for the towers (pixels away from the axis).
    pub(super) sky: f32,
    /// Pixels per unit of height.
    pub(super) unit: f32,
}

impl Frame {
    /// The screen direction the time axis runs along.
    pub(super) fn lane(&self) -> Axis {
        match self.orientation {
            Orientation::Horizontal => Axis::Horizontal,
            Orientation::Vertical => Axis::Vertical,
        }
    }

    pub(super) fn point(&self, u: f32, v: f32) -> V2 {
        match self.orientation {
            Orientation::Horizontal => v2(self.zero + u, self.axis - v),
            Orientation::Vertical => v2(self.axis + v, self.zero + u),
        }
    }

    pub(super) fn rect(&self, u0: f32, u1: f32, v0: f32, v1: f32) -> Rect {
        Rect::from_two_pos(self.point(u0, v0), self.point(u1, v1))
    }

    pub(super) fn uv(&self, p: V2) -> (f32, f32) {
        match self.orientation {
            Orientation::Horizontal => (p.x - self.zero, self.axis - p.y),
            Orientation::Vertical => (p.y - self.zero, p.x - self.axis),
        }
    }

    /// Screen coordinate along the axis of a point, and the view's extent along it.
    pub(super) fn along(&self, p: V2) -> f32 {
        self.lane().of(p)
    }

    pub(super) fn start(&self) -> f32 {
        self.lane().start(self.area)
    }

    pub(super) fn end(&self) -> f32 {
        self.start() + self.length()
    }

    pub(super) fn length(&self) -> f32 {
        self.lane().len(self.area)
    }

    /// The move of `d` pixels along the axis.
    pub(super) fn along_by(&self, d: f32) -> V2 {
        let mut by = V2::ZERO;
        self.lane().set(&mut by, d);
        by
    }

    /// How far the sky reaches from the axis (pixels).
    pub(super) fn sky_depth(&self) -> f32 {
        match self.orientation {
            Orientation::Horizontal => self.axis - self.area.top(),
            Orientation::Vertical => self.area.right() - self.axis,
        }
    }

    /// The angle of a gradient running from the sky's top down to the axis (towers grow to the right in the
    /// vertical view: the sky's top is the right edge).
    pub(super) fn sky_angle(&self) -> f32 {
        match self.orientation {
            Orientation::Horizontal => 180.0,
            Orientation::Vertical => 270.0,
        }
    }

    /// The angle of a gradient running along the axis from the oldest side to the newest.
    pub(super) fn age_angle(&self) -> f32 {
        match self.orientation {
            Orientation::Horizontal => 90.0,
            Orientation::Vertical => 180.0,
        }
    }

    /// The shape that suits a segment: its width along the axis per pixel away from it.
    pub(super) fn segment_shape(&self) -> f32 {
        match self.orientation {
            Orientation::Horizontal => tm::SEGMENT_SHAPE,
            Orientation::Vertical => 1.0 / tm::SEGMENT_SHAPE,
        }
    }

    /// The lane positions in view.
    pub(super) fn lane_range(&self) -> Reach {
        Reach { lo: self.start() - self.zero, hi: self.end() - self.zero }
    }
}

/// How a column stands on screen: its height, whether it is cut at the reference height, and pixels per unit of its
/// segments.
#[derive(Clone, Copy)]
pub(super) struct Stand {
    pub(super) h: f32,
    pub(super) cut: bool,
    pub(super) scale: f32,
}

impl Stand {
    /// How far the fade of a cut column reaches down from its top.
    pub(super) fn fade(&self) -> f32 {
        tm::CUT_FADE.min(self.h / 2.0)
    }

    /// A segment starting this high is hidden by the fade of a cut column (none in a column that is not cut).
    pub(super) fn hidden_from(&self) -> f32 {
        if self.cut { self.h - self.fade() / 2.0 } else { f32::INFINITY }
    }

    /// The mark above a cut column that stands for its hidden segments (selected ones, the keyboard's item).
    pub(super) fn mark(&self) -> Reach {
        let lo = self.h + tm::HIDDEN_GAP;
        Reach { lo, hi: lo + tm::HIDDEN_MARK }
    }
}

impl Timeline {
    /// How column `i` stands on screen, grown by `grow`.
    pub(super) fn stand(&self, i: ColumnIx, grow: f32) -> Stand {
        let (column, reference) = (self.sky[i], self.sky.reference());
        let unit = self.frame.unit * column.scale;
        let cut = column.height() > reference * tm::CUT_FROM;
        let h = (column.height().min(reference) * self.frame.unit).max(tm::TOWER_MIN).min(self.frame.sky) * grow;
        // A column raised to the least height spreads its segments over it.
        let scale = if column.units * unit < tm::TOWER_MIN { h / column.units.max(1e-3) } else { unit * grow };
        Stand { h, cut, scale }
    }

    /// The lane positions column `i` covers: its share of its tower, with a gap to the next one.
    pub(super) fn lane_of(&self, i: ColumnIx) -> Reach {
        let tower = self.sky[self.sky[i].tower];
        let columns = tower.columns();
        let width = self.sky.bar() / columns.len() as f32;
        let lo = tower.u + width * i.since(columns.start()) as f32;
        let gap = if Some(i) == columns.last() { 0.0 } else { tm::SEGMENT_GAP };
        Reach { lo, hi: lo + width - gap }
    }

    /// Where the segment at position `pos` of a column standing as `st` lies across the axis (at least a pixel); one
    /// the fade of a cut column hides is the column's mark above it.
    pub(super) fn span(&self, pos: SkyPos, st: Stand) -> Reach {
        let v0 = self.sky.base(pos) * st.scale;
        if v0 >= st.hidden_from() {
            return st.mark();
        }
        let v1 = ((self.sky.base(pos) + self.sky.weight(pos)) * st.scale).min(st.h);
        Reach { lo: v0, hi: v1.max(v0 + 1.0) }
    }

    /// The segments of column `i`, standing as `st`, the fade hides.
    pub(super) fn hidden(&self, i: ColumnIx, st: Stand) -> Span<SkyPos> {
        self.sky.above(i, st.hidden_from() / st.scale)
    }

    /// The segment at position `pos` on screen (at full height); a hidden one is its column's mark.
    pub(super) fn segment_rect(&self, pos: SkyPos) -> Option<Rect> {
        let i = self.sky.column_of(pos)?;
        let (lane, up) = (self.lane_of(i), self.span(pos, self.stand(i, 1.0)));
        Some(self.frame.rect(lane.lo, lane.hi, up.lo, up.hi))
    }

    /// Where the item at window point `p` stands on the axis: the segment there, else one from the middle of the column
    /// nearest to it along the axis.
    pub(super) fn when_at(&self, p: V2) -> Option<When> {
        let near = || {
            let (u, _) = self.frame.uv(p);
            let positions = self.sky[self.sky.column_at(self.sky.tower_near(u)?, u)].positions();
            Some(positions.reaching(positions.len() / 2))
        };
        let pos = self.hit(p).and_then(Hit::segment).or_else(near)?;
        self.towers.times.get(self.sky.row_at(pos)?.as_usize()).copied()
    }

    /// What lies under window point `p` in the last paint.
    pub(super) fn hit(&self, p: V2) -> Option<Hit> {
        if !self.frame.area.contains(p) {
            return None;
        }
        if let Some(label) = self.axis.labels.iter().find(|label| label.rect.contains(p)) {
            return Some(Hit::Label(label.stretch));
        }
        let (u, v) = self.frame.uv(p);
        // The bar with a little room around a thin one.
        let bar = self.sky.bar();
        let slack = ((tm::HOVER_BAR - bar) / 2.0).max(0.0);
        if v.abs() <= tm::GAP_HOT
            && let Some(next) = self.sky.tower_after(u)
            && let Some(prev) = next.prev()
            && self.sky.tower(next).is_some_and(|t| t.after_jump)
            && u > self.sky[prev].u + bar + slack
        {
            return Some(Hit::Gap(next));
        }
        let i = self.sky.tower_at(u)?;
        if u - self.sky[i].u > bar + slack {
            return None;
        }
        let column = self.sky.column_at(i, u);
        let st = self.stand(column, 1.0);
        let top = if st.cut { st.mark().hi } else { st.h } + 1.0;
        if v < 0.0 || v > top {
            return None;
        }
        let cut = st.cut && v >= st.h - st.fade();
        // In the fade of a cut column: its highest segment still seen, not one the fade hides.
        let v = v.min(st.hidden_from() - 0.5);
        let units = (v / st.scale).min(self.sky[column].units);
        let pos = self.sky.segment_at(column, units)?;
        Some(if cut { Hit::Cut { column, pos } } else { Hit::Segment(pos) })
    }
}

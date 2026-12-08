//! Where the timeline's parts lie on screen: the frame of the axis, how a tower stands, the segments' and towers'
//! places, and what lies under the pointer.

use super::Timeline;
use crate::model::{SkyPos, Stretch, TowerIx, When};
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
    /// The fade of a cut tower (or the mark above it), and its highest segment still seen (what a press takes).
    Cut { tower: TowerIx, pos: SkyPos },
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

    /// The lane positions in view.
    pub(super) fn lane_range(&self) -> Reach {
        Reach { lo: self.start() - self.zero, hi: self.end() - self.zero }
    }
}

/// How a tower stands on screen: its height, whether it is cut at the reference height, and pixels per unit of its
/// segments.
#[derive(Clone, Copy)]
pub(super) struct Stand {
    pub(super) h: f32,
    pub(super) cut: bool,
    pub(super) scale: f32,
}

impl Stand {
    /// How far the fade of a cut tower reaches down from its top.
    pub(super) fn fade(&self) -> f32 {
        tm::CUT_FADE.min(self.h / 2.0)
    }

    /// A segment starting this high is hidden by the fade of a cut tower (none in a tower that is not cut).
    pub(super) fn hidden_from(&self) -> f32 {
        if self.cut { self.h - self.fade() / 2.0 } else { f32::INFINITY }
    }

    /// The mark above a cut tower that stands for its hidden segments (selected ones, the keyboard's item).
    pub(super) fn mark(&self) -> Reach {
        let lo = self.h + tm::HIDDEN_GAP;
        Reach { lo, hi: lo + tm::HIDDEN_MARK }
    }
}

impl Timeline {
    /// A tower's width.
    pub(super) fn bar(&self) -> f32 {
        (self.sky.pitch() * tm::BAR_SHARE).max(tm::BAR_MIN)
    }

    /// How tower `i` stands on screen, grown by `grow`.
    pub(super) fn stand(&self, i: TowerIx, grow: f32) -> Stand {
        let units = self.sky[i].units;
        let cut = units > self.sky.reference();
        let h = (units.min(self.sky.reference()) * self.frame.unit).max(tm::TOWER_MIN).min(self.frame.sky) * grow;
        // A tower raised to the least height spreads its segments over it.
        let scale = if units * self.frame.unit < tm::TOWER_MIN { h / units.max(1e-3) } else { self.frame.unit * grow };
        Stand { h, cut, scale }
    }

    /// Where the segment at position `pos` of a tower standing as `st` lies across the axis (at least a pixel); one
    /// the fade of a cut tower hides is the tower's mark above it.
    pub(super) fn span(&self, pos: SkyPos, st: Stand) -> Reach {
        let v0 = self.sky.base(pos) * st.scale;
        if v0 >= st.hidden_from() {
            return st.mark();
        }
        let v1 = ((self.sky.base(pos) + self.sky.weight(pos)) * st.scale).min(st.h);
        Reach { lo: v0, hi: v1.max(v0 + 1.0) }
    }

    /// The first position of tower `i` the fade hides (the end of the tower's positions where it hides none).
    pub(super) fn first_hidden(&self, i: TowerIx, st: Stand) -> SkyPos {
        self.sky.first_above(self.sky[i].positions(), st.hidden_from() / st.scale)
    }

    /// The segment at position `pos` on screen (at full height); a hidden one is its tower's mark.
    pub(super) fn segment_rect(&self, pos: SkyPos) -> Option<Rect> {
        let i = self.sky.tower_of(pos)?;
        let Reach { lo: v0, hi: v1 } = self.span(pos, self.stand(i, 1.0));
        let u = self.sky[i].u;
        Some(self.frame.rect(u, u + self.bar(), v0, v1))
    }

    /// Where the tower at screen position `along` stands on the axis, else the nearest one.
    pub(super) fn when_at(&self, along: f32) -> Option<When> {
        let u = along - self.frame.zero;
        Some(self.sky[self.sky.tower_near(u)?].when)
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
        let slack = ((tm::BAR_MIN * 3.0 - self.bar()) / 2.0).max(0.0);
        if v.abs() <= tm::GAP_HOT
            && let Some(next) = self.sky.tower_after(u)
            && let Some(prev) = next.prev()
            && self.sky.tower(next).is_some_and(|t| t.after_jump)
            && u > self.sky[prev].u + self.bar() + slack
        {
            return Some(Hit::Gap(next));
        }
        let i = self.sky.tower_at(u)?;
        let du = u - self.sky[i].u;
        let st = self.stand(i, 1.0);
        let top = if st.cut { st.mark().hi } else { st.h } + 1.0;
        if du > self.bar() + slack || v < 0.0 || v > top {
            return None;
        }
        let cut = st.cut && v >= st.h - st.fade();
        // In the fade of a cut tower: its highest segment still seen, not one the fade hides.
        let v = v.min(st.hidden_from() - 0.5);
        let units = (v / st.scale).min(self.sky[i].units);
        let pos = self.sky.segment_at(i, units)?;
        Some(if cut { Hit::Cut { tower: i, pos } } else { Hit::Segment(pos) })
    }
}

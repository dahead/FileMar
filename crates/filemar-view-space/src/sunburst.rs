//! One frame of the sunburst (`SUNBURST`): the focus folder as the center disc with its name and size, each
//! level below it a ring further out, every node an arc whose angle is its size, clockwise from 12 o'clock and largest
//! first (`model::icicle` laid out over a full turn instead of a width, so the icicle's glide also zooms the
//! sunburst: the arc of a folder browsed into opens to the full circle while the rings slide inward). Arcs under one
//! degree are summed into a gray rest arc. Names stand horizontally in the middle of the arcs they fit in; the side
//! list ([`super::sun_list`]) and the tooltip name the rest.

use super::Space;
use super::{Hit, NONE};
use crate::model::{self, IcicleFrame as Frame};
use crate::theme::{self as ts, SpaceColors};
use filemar_ui_base::color::RgbaExt as _;
use filemar_ui_base::format::size_human;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Painter, Size, faded};
use filemar_view::view_cx::ViewMut;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// An arc around the chart's center: radii from the center (`r0` = 0: a disc or a slice of it) and angles in radians
/// clockwise from 12 o'clock.
#[derive(Clone, Copy, Debug)]
pub(super) struct Sector {
    pub(crate) r0: f32,
    pub(crate) r1: f32,
    pub(crate) a0: f32,
    pub(crate) a1: f32,
}

impl Sector {
    /// Whether the point `(radius, angle)` (from [`polar`]) lies in the arc.
    pub(super) fn contains(&self, (r, a): (f32, f32)) -> bool {
        r >= self.r0 && r < self.r1 && a >= self.a0 && a < self.a1
    }

    fn span(&self) -> f32 {
        self.a1 - self.a0
    }

    fn whole(&self) -> bool {
        self.span() >= TAU - 1e-4
    }

    /// The smallest rectangle around the arc on screen.
    fn bounds(&self, center: V2) -> Rect {
        let (mut lo, mut hi) = (v2(f32::MAX, f32::MAX), v2(f32::MIN, f32::MIN));
        let mut add = |p: V2| {
            (lo.x, lo.y, hi.x, hi.y) = (lo.x.min(p.x), lo.y.min(p.y), hi.x.max(p.x), hi.y.max(p.y));
        };
        // The ends of both edges, and the outer edge where it passes 12, 3, 6 or 9 o'clock.
        for a in [self.a0, self.a1] {
            add(at(center, self.r0, a));
            add(at(center, self.r1, a));
        }
        let mut a = (self.a0 / FRAC_PI_2).ceil() * FRAC_PI_2;
        while a < self.a1 {
            add(at(center, self.r1, a));
            a += FRAC_PI_2;
        }
        Rect::from_min_max(lo, hi)
    }
}

/// Screen point `p` around `center`: its distance and its angle clockwise from 12 o'clock (0 to 2π).
pub(super) fn polar(center: V2, p: V2) -> (f32, f32) {
    let (dx, dy) = (p.x - center.x, p.y - center.y);
    let a = dx.atan2(-dy);
    (dx.hypot(dy), if a < 0.0 { a + TAU } else { a })
}

/// The screen point at distance `r` and angle `a` around `center`.
fn at(center: V2, r: f32, a: f32) -> V2 {
    v2(center.x + r * a.sin(), center.y - r * a.cos())
}

/// The outline of `s` into `out` (replaced): the outer edge, then the inner edge back (or the center).
fn outline(center: V2, s: Sector, out: &mut Vec<V2>) {
    out.clear();
    let steps = (s.span() / ts::ARC_STEP).ceil().max(1.0) as usize;
    let angle = |i: usize| s.a0 + s.span() * i as f32 / steps as f32;
    out.extend((0..=steps).map(|i| at(center, s.r1, angle(i))));
    if s.r0 <= 0.5 {
        out.push(center);
    } else {
        out.extend((0..=steps).rev().map(|i| at(center, s.r0, angle(i))));
    }
}

/// The sunburst's center and the reused points of one arc.
#[derive(Default)]
pub(super) struct Rings {
    center: V2,
    ring: Vec<V2>,
}

impl Rings {
    pub(super) fn center(&self) -> V2 {
        self.center
    }
}

impl Space {
    /// Lays out this frame's arcs and the side list's rows into the hit list; returns whether a glide still runs.
    pub(super) fn sunburst_layout(&mut self, now: f64, duration: f32) -> bool {
        let chart = self.sun_list_place();
        self.map.clear_hits();
        let Some(tree) = self.slot.model().cloned() else { return false };
        // The sunburst does not zoom along its rings: it always shows the focus whole.
        self.framing.fit_window(&self.spans);
        let (window, top, gliding) = self.current(now, duration);
        let base = self.base(gliding);
        let base_depth = f32::from(self.depth(base));
        let r_max = chart.width().min(chart.height()) / 2.0;
        let ring = r_max / f32::from(ts::RINGS + 1);
        self.rings.center = chart.center();
        let levels = (top - base_depth).ceil() as u16 + ts::RINGS + 1;
        let frame = Frame { base, levels, window, width: TAU, min: ts::ARC_MIN };
        model::icicle_layout(&tree, &self.spans, frame, self.framing.bars_mut());
        for b in self.framing.bars() {
            // Rings counted from the center disc (0), sliding while the chart glides.
            let q = base_depth + f32::from(b.level) - top;
            let (r0, r1) = ((q * ring).max(0.0), ((q + 1.0) * ring).min(r_max));
            let (a0, a1) = (b.x0.max(0.0), b.x1.min(TAU));
            if r1 <= r0 || a1 <= a0 {
                continue;
            }
            let arc = Sector { r0, r1, a0, a1 };
            let rect = arc.bounds(self.rings.center);
            self.map.push(Hit {
                rect,
                node: b.node,
                parent: b.parent,
                level: b.level,
                opened: false,
                tail: b.tail,
                arc: Some(arc),
            });
        }
        self.sun_list_layout();
        gliding
    }

    pub(super) fn paint_sunburst(&mut self, vcx: &mut ViewMut<'_>, pt: &mut Painter, colors: &SpaceColors) {
        let Some(tree) = self.slot.model().cloned() else { return };
        let hits = self.map.take_hits();
        let mut ring = std::mem::take(&mut self.rings.ring);
        let (center, hovered) = (self.rings.center, self.hover.hovered());
        let mut size = String::new();
        for h in &hits {
            let Some(arc) = h.arc else { continue };
            let (fill, selected) = self.fill(&vcx.read(), &tree, h.node, h.parent, colors);
            // A gap between neighbors: off the outer edge, and at the end of an arc that is not a whole ring.
            let mut shape = Sector { r1: (arc.r1 - ts::GAP).max(arc.r0), ..arc };
            if !arc.whole() {
                shape.a1 = (arc.a1 - ts::GAP / arc.r1.max(1.0)).max(arc.a0);
            }
            outline(center, shape, &mut ring);
            pt.polygon(&ring, fill);
            let lit = hovered.is_some_and(|n| h.node != NONE && crate::model::is_below(&tree, n, h.node));
            if lit {
                pt.polygon(&ring, colors.hover);
            }
            let first = ring[0];
            ring.push(first);
            if selected || (h.node != NONE && self.drops.is_drop(h.node)) {
                pt.polyline(&ring, ts::OUTLINE, colors.selected);
            } else if vcx.core.viewport().keyboard_focus() && self.picks.is_cursor(h.node) {
                pt.polyline(&ring, 1.0, colors.focus_ring);
            }
            if h.node == NONE {
                continue;
            }
            let ink = fill.text_on();
            let name = super::pick::node_name(&tree, h.node);
            if arc.r0 <= 0.0 && arc.whole() {
                size.clear();
                size_human(tree.nodes[h.node as usize].size, &mut size);
                center_label(pt, center, arc.r1, &name, &size, ink);
            } else {
                arc_label(pt, center, shape, &name, ink);
            }
        }
        self.paint_sun_list(&vcx.read(), pt, colors, &tree, &hits);
        self.map.put_hits(hits);
        self.rings.ring = ring;
    }
}

/// The center disc's name and size below it, where the disc is wide enough.
fn center_label(pt: &mut Painter, center: V2, radius: f32, name: &str, size: &str, ink: gpui::Rgba) {
    let (body, small) = (pt.line_height(Size::Body), pt.line_height(Size::Small));
    // The width of the disc at the lines' height.
    let half = (body + small) / 2.0;
    let room = 2.0 * (radius * radius - half * half).max(0.0).sqrt() - 2.0 * ts::TEXT_PAD;
    if room < ts::TEXT_MIN {
        return;
    }
    let (line, _) = pt.name_line(name, ink, room);
    let w = f32::from(line.width());
    pt.line(&line, center.x - w / 2.0, center.y - small / 2.0, Size::Body);
    let size_line = pt.shape(size, Size::Small, faded(ink, 0.75));
    let w = f32::from(size_line.width());
    if w <= room {
        pt.line(&size_line, center.x - w / 2.0, center.y + body / 2.0, Size::Small);
    }
}

/// A name standing horizontally in the middle of an arc where a line of text fits into it: the arc taken as a
/// straight band (as long as its chord, as thick as its ring) tilted by its angle.
fn arc_label(pt: &mut Painter, center: V2, s: Sector, name: &str, ink: gpui::Rgba) {
    let (mid_r, mid_a) = ((s.r0 + s.r1) / 2.0, (s.a0 + s.a1) / 2.0);
    let len = 2.0 * mid_r * (s.span().min(PI) / 2.0).sin();
    let thick = s.r1 - s.r0;
    let h = pt.line_height(Size::Small);
    let (sin, cos) = (mid_a.sin().abs(), mid_a.cos().abs());
    // A line box w × h fits the band where w·sin + h·cos ≤ thick (across) and w·cos + h·sin ≤ len (along).
    let across = if sin > 1e-3 { (thick - h * cos) / sin } else { f32::MAX };
    let along = if cos > 1e-3 { (len - h * sin) / cos } else { f32::MAX };
    let room = across.min(along) - 2.0 * ts::TEXT_PAD;
    if room < ts::TEXT_MIN || thick < h || len < h {
        return;
    }
    let (line, _) = pt.name_line_in(name, Size::Small, ink, room);
    let p = at(center, mid_r, mid_a);
    pt.line(&line, p.x - f32::from(line.width()) / 2.0, p.y, Size::Small);
}

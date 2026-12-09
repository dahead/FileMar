//! The metro map's stations: white circles ringed in their line's color (the top ringed in ink) with bold names, the
//! count of subfolders not shown after the top's and the tab's name, and the tab's station filled orange with a soft
//! halo under the "YOU" tag. A selected station is filled with the accent color, the one under the pointer or a drag
//! gets a soft halo, the focused one a focus ring, a search match the accent ring. The states: a cut folder has a
//! dashed ring, a link a hollow one, a folder without access is gray with a red rim and crossed out like a closed
//! station, a hidden one and one the search leaves out fade (the latter without its name), tags are dots after the
//! name. A new station grows, a gone one shrinks away.

use super::geo::CountHit;
use super::paint::{CULL, Scene};
use super::top_name;
use crate::model::{Side, StationKind};
use crate::theme::{self as tm, MetroColors};
use filemar_fs::tree::{NodeFlag, NodeId};
use filemar_i18n::t;
use filemar_ui_base::axis::Orientation;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Painter, Size, faded};
use filemar_ui_base::theme::metrics as m;
use filemar_view::marks;
use filemar_view::view_cx::ViewRead;
use std::f32::consts::TAU;

/// Opacity of the halo around "YOU".
const HALO: f32 = 0.22;
/// Opacity of the halo of the station a drag is over.
const DROP_ALPHA: f32 = 0.4;
/// Points of an arc of a dashed ring, and the share of each dash that is drawn.
const ARC_POINTS: usize = 5;
const DASHES_MIN: usize = 6;

/// Where a station's name stands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LabelPlace {
    /// Centered above the station (above the "YOU" tag when the tab is there).
    Above,
    /// Left of the station, ending at it.
    Before,
    /// Below the station, starting at its left edge.
    Below,
    /// Right of the station.
    After,
}

impl LabelPlace {
    /// Where the name of a station of `kind` stands on a map lying `orientation`, a stop's on its `side`.
    fn of(kind: StationKind, orientation: Orientation, side: Side) -> LabelPlace {
        match (kind, orientation, side) {
            (StationKind::Top, Orientation::Vertical, _) => LabelPlace::Above,
            (StationKind::Top, Orientation::Horizontal, _) => LabelPlace::Before,
            (StationKind::Stop, Orientation::Horizontal, _) => LabelPlace::Below,
            (StationKind::Stop, Orientation::Vertical, Side::Before) => LabelPlace::Before,
            (StationKind::Stop, Orientation::Vertical, Side::After) => LabelPlace::After,
        }
    }
}

/// The text size of the name of a station of `kind`.
fn label_size(kind: StationKind) -> Size {
    match kind {
        StationKind::Top => Size::MapTitle,
        StationKind::Stop => Size::Map,
    }
}

/// The ring of a station's circle: its color and its width on screen.
#[derive(Clone, Copy)]
struct Ring {
    color: gpui::Rgba,
    width: f32,
}

/// How a station's circle is drawn: the circle on screen, its ring, whether it is selected, and its opacity.
#[derive(Clone, Copy)]
struct StationLook {
    shape: Rect,
    ring: Ring,
    selected: bool,
    alpha: f32,
}

impl Scene<'_> {
    /// The stations with their names and "+n" counts (whose rectangles go into `counts`), then "YOU".
    pub(super) fn paint_stations(
        &self,
        vcx: &ViewRead<'_>,
        pt: &mut Painter,
        c: &MetroColors,
        counts: &mut Vec<CountHit>,
    ) {
        let geo = &self.geo;
        let z = geo.camera.zoom;
        let view = geo.area.shrink2(v2(-CULL, -CULL));
        let names = z >= tm::LABEL_ZOOM_MIN;
        let orientation = geo.plan.orientation();
        let max = tm::label_max(orientation);
        let tree = self.slot.get();
        let travelling = geo.travel.travelling();
        let focus = self.focus;
        for (g, _, share) in geo.ghosts() {
            let p = geo.at(g.at);
            let r = tm::STOP_RADIUS * z * share;
            if view.contains(p) && r > 0.0 {
                let shape = Rect::from_center_size(p, v2(2.0 * r, 2.0 * r));
                pt.outlined(shape, r, faded(c.station, share), tm::STOP_RING * z * share, faded(c.line(g.line), share));
            }
        }
        for (s, st) in geo.plan.map().iter() {
            // The map is laid out again before it is painted, so no station's folder is gone here.
            let Some(node) = st.node else { continue };
            let p = geo.station_screen(s);
            if !view.contains(p) {
                continue;
            }
            // While "YOU" travels, its station waits as a plain one.
            let here = geo.plan.here() == Some(s) && !travelling;
            let grown = geo.travel.growth(s);
            let r = geo.station_radius(s) * grown;
            let shape = Rect::from_center_size(p, v2(2.0 * r, 2.0 * r));
            // The top neither fades nor takes a line's color.
            let (alpha, color, left_out) = match st.kind {
                StationKind::Top => (1.0, c.ink, false),
                StationKind::Stop => {
                    (self.alpha(node), c.line_in(st.line, self.states.color(node)), self.search.faded(node))
                }
            };
            let alpha = alpha * grown;
            if self.drops.is_drop(s) {
                pt.circle_filled(p, r * tm::HOVER_HALO, faded(c.selected, DROP_ALPHA));
            } else if self.hover.is_hovered(s) && !here {
                pt.circle_filled(p, r * tm::HOVER_HALO, faded(color, tm::HOVER_ALPHA));
            }
            let selected = self.stations.selected(geo.plan, vcx.core, s);
            if here {
                self.paint_you(pt, c, p, r, selected);
            } else {
                let ring = Ring { color, width: tm::ring(st.kind) * z * grown };
                self.paint_station(pt, c, node, StationLook { shape, ring, selected, alpha });
            }
            if self.search.matches(node) {
                pt.circle_stroke(p, r + tm::FOCUS_GAP, tm::MATCH_RING * z, c.matched);
            }
            if focus == Some(s) {
                pt.circle_stroke(p, r + tm::FOCUS_GAP, tm::FOCUS_WIDTH, c.ink);
            }
            if !names || left_out {
                continue;
            }
            let size = label_size(st.kind);
            let name = match st.kind {
                StationKind::Top => top_name(self.slot).unwrap_or_default(),
                StationKind::Stop => tree.map_or("", |t| t.name(node)),
            };
            let (shaped, _) = pt.name_line_in(name, size, faded(c.label, alpha), max);
            let w = f32::from(shaped.width());
            let (gap, h) = (tm::LABEL_GAP, pt.line_height(size));
            let place = LabelPlace::of(st.kind, orientation, st.side);
            let (x, y) = match place {
                LabelPlace::Above => {
                    let above = if here { self.tag_top(pt, p, r) } else { shape.top() };
                    (p.x - w / 2.0, above - gap - h / 2.0)
                }
                LabelPlace::Before => (shape.left() - gap - w, p.y),
                LabelPlace::Below => (p.x - r, shape.bottom() + gap + h / 2.0),
                LabelPlace::After => (shape.right() + gap, p.y),
            };
            pt.line(&shaped, x, y, size);
            // After the name (before it, for a stop's name standing left of its station): the tags, then the count.
            let before = match (st.kind, place) {
                (StationKind::Stop, LabelPlace::Before) => true,
                (StationKind::Stop, LabelPlace::Above | LabelPlace::Below | LabelPlace::After) => false,
                (StationKind::Top, _) => false,
            };
            let tags = self.states.tags(node);
            let mut end = if before { x } else { x + w };
            if !tags.is_empty() {
                let dots = marks::dots_width(tags);
                let left = if before { end - m::TAG_GAP - dots } else { end + m::TAG_GAP };
                marks::paint_dots(pt, left, y, tags, vcx.status().tag_colors, c.ground);
                end = if before { left } else { left + dots };
            }
            // The top and "YOU" say how many subfolders they leave out.
            let counted = here
                || match st.kind {
                    StationKind::Top => true,
                    StationKind::Stop => false,
                };
            if counted && st.hidden > 0 {
                let count = filemar_i18n::tn!("metro.more", st.hidden as usize, st.hidden);
                let counted = pt.shape(&count, Size::Small, c.count);
                let cw = f32::from(counted.width());
                let cx = if before { end - tm::COUNT_GAP - cw } else { end + tm::COUNT_GAP };
                pt.line(&counted, cx, y, Size::Small);
                let ch = pt.line_height(Size::Small);
                counts.push(CountHit { rect: Rect::from_min_size(v2(cx, y - ch / 2.0), v2(cw, ch)), station: s });
            }
        }
        if travelling && let Some(p) = geo.you_screen() {
            let r = geo.plan.here().map_or(0.0, |s| geo.station_radius(s));
            self.paint_you(pt, c, p, r, false);
        }
        self.paint_tag(pt, c);
    }

    /// A station's circle in its states: ringed, filled white or (selected) in the accent color, hollow for a link,
    /// gray with a red rim and crossed out without access, with a dashed ring when cut.
    fn paint_station(&self, pt: &mut Painter, c: &MetroColors, node: NodeId, look: StationLook) {
        let StationLook { shape, ring, selected, alpha } = look;
        let z = self.geo.camera.zoom;
        let (p, r) = (shape.center(), shape.width() / 2.0);
        let denied = self.flag(node, NodeFlag::Denied);
        let (fill, rim) = match () {
            _ if selected => (c.selected, ring.color),
            _ if denied => (c.denied_fill, c.denied),
            _ if self.flag(node, NodeFlag::Link) => (c.ground, ring.color),
            _ => (c.station, ring.color),
        };
        let width = ring.width;
        if self.states.cut(node) {
            pt.circle_filled(p, r, faded(fill, alpha));
            dashed_ring(pt, p, r - width / 2.0, width, faded(rim, alpha), z);
        } else {
            pt.outlined(shape, r, faded(fill, alpha), width, faded(rim, alpha));
        }
        if denied {
            let d = v2(r, -r) * (tm::CROSS_REACH / std::f32::consts::SQRT_2);
            pt.polyline(&[p - d, p + d], tm::CROSS * z, faded(c.denied, alpha));
        }
    }

    /// The station of "YOU" at `p` with radius `r`: filled orange with a white ring (an accent ring when selected)
    /// inside a soft halo.
    fn paint_you(&self, pt: &mut Painter, c: &MetroColors, p: V2, r: f32, selected: bool) {
        let shape = Rect::from_center_size(p, v2(2.0 * r, 2.0 * r));
        pt.circle_filled(p, r * tm::YOU_HALO, faded(c.you, HALO));
        let ring = if selected { c.selected } else { c.station };
        pt.outlined(shape, r, c.you, tm::YOU_RING * self.geo.camera.zoom, ring);
    }

    /// The top edge of the "YOU" tag above a station of radius `r` (on screen) at `p`.
    fn tag_top(&self, pt: &Painter, p: V2, r: f32) -> f32 {
        let height = pt.line_height(Size::Map) + tm::YOU_PAD;
        p.y - r * tm::YOU_HALO - tm::YOU_GAP - tm::YOU_POINTER_HEIGHT - height
    }

    /// The "YOU" tag above the tab's station, pointing down at it.
    fn paint_tag(&self, pt: &mut Painter, c: &MetroColors) {
        let (Some(s), Some(p)) = (self.geo.plan.here(), self.geo.you_screen()) else { return };
        let r = self.geo.station_radius(s);
        let line = pt.shape(t("metro.you"), Size::Map, c.you_text);
        let size = v2(f32::from(line.width()) + 2.0 * tm::YOU_PAD, pt.line_height(Size::Map) + tm::YOU_PAD);
        let tip = p.y - r * tm::YOU_HALO - tm::YOU_GAP;
        let bottom = tip - tm::YOU_POINTER_HEIGHT;
        let tag = Rect::from_min_size(v2(p.x - size.x / 2.0, self.tag_top(pt, p, r)), size);
        pt.rect(tag, tm::YOU_RADIUS, c.you);
        let w = tm::YOU_POINTER;
        // The pointer overlaps the tag a little, so no seam shows between them.
        pt.polygon(&[v2(p.x - w, bottom - 1.0), v2(p.x + w, bottom - 1.0), v2(p.x, tip)], c.you);
        pt.line(&line, tag.left() + tm::YOU_PAD, tag.center().y, Size::Map);
    }
}

/// A dashed ring of radius `r` around `p` at zoom `z`.
fn dashed_ring(pt: &mut Painter, p: V2, r: f32, width: f32, color: gpui::Rgba, z: f32) {
    let around = TAU * r;
    let dashes = ((around / ((tm::DASH + tm::DASH_GAP) * z)).round() as usize).max(DASHES_MIN);
    let share = tm::DASH / (tm::DASH + tm::DASH_GAP);
    let step = TAU / dashes as f32;
    let mut points = [V2::ZERO; ARC_POINTS];
    for k in 0..dashes {
        let a0 = k as f32 * step;
        for (i, point) in points.iter_mut().enumerate() {
            let a = a0 + step * share * i as f32 / (ARC_POINTS - 1) as f32;
            *point = p + v2(a.cos(), a.sin()) * r;
        }
        pt.polyline(&points, width, color);
    }
}

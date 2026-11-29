//! The metro map's stations: white circles ringed in their line's color (the top ringed in ink) with bold names, the
//! count of subfolders not shown after the top's and the tab's name, and the tab's station filled orange with a soft
//! halo under the "YOU" tag. A selected station is filled with the accent color, the one under the pointer or a drag
//! gets a soft halo, the focused one a focus ring, a search match the accent ring. The states: a cut folder has a
//! dashed ring, a link a hollow one, a folder without access is gray with a red rim and crossed out like a closed
//! station, a hidden one and one the search leaves out fade (the latter without its name), tags are dots after the
//! name. A new station grows, a gone one shrinks away.

use super::super::annotations;
use super::super::geom::{Rect, V2, v2};
use super::super::text::{Painter, Size, faded};
use super::Metro;
use super::paint::CULL;
use crate::list::view_cx::ViewRead;
use crate::theme::metrics as m;
use crate::theme::metro::{self as tm, MetroColors};
use filemar_i18n::t;
use filemar_scenes::metro::{Orientation, Side, StationKind};
use filemar_scenes::scape::Node;
use std::f32::consts::TAU;

/// Opacity of the halo around "YOU".
const HALO: f32 = 0.22;
/// Opacity of the halo of the station a drag is over.
const DROP_ALPHA: f32 = 0.4;
/// Points of an arc of a dashed ring, and the share of each dash that is drawn.
const ARC_POINTS: usize = 5;
const DASHES_MIN: usize = 6;

impl Metro {
    /// The stations with their names and "+n" counts (whose rectangles go into `counts`), then "YOU".
    pub(super) fn paint_stations(
        &self,
        vcx: &ViewRead<'_>,
        pt: &mut Painter,
        c: &MetroColors,
        counts: &mut Vec<(Rect, u32)>,
    ) {
        let z = self.camera.zoom;
        let view = self.counts.area().shrink2(v2(-CULL, -CULL));
        let names = z >= tm::LABEL_ZOOM_MIN;
        let horizontal = self.orientation() == Orientation::LeftRight;
        let max = if horizontal { tm::LABEL_MAX_HORIZONTAL } else { tm::LABEL_MAX };
        let tree = self.slot.get();
        let travelling = self.travelling();
        let focus = self.cursor_station().filter(|_| vcx.core.viewport().keyboard_focus() && !self.board.focus);
        for (g, _, share) in self.ghosts() {
            let p = self.at(g.d, g.b);
            let r = tm::STOP_RADIUS * z * share;
            if view.contains(p) && r > 0.0 {
                let shape = Rect::from_center_size(p, v2(2.0 * r, 2.0 * r));
                pt.outlined(shape, r, faded(c.station, share), tm::STOP_RING * z * share, faded(c.line(g.line), share));
            }
        }
        for (s, st) in self.plan.map().stations.iter().enumerate() {
            let s = s as u32;
            let p = self.station_screen(s);
            if !view.contains(p) {
                continue;
            }
            let top = st.kind == StationKind::Top;
            // While "YOU" travels, its station waits as a plain one.
            let here = self.plan.here() == Some(s) && !travelling;
            let grown = self.growth(s);
            let r = self.station_radius(s) * grown;
            let alpha = (if top { 1.0 } else { self.alpha(st.node) }) * grown;
            let shape = Rect::from_center_size(p, v2(2.0 * r, 2.0 * r));
            let ring = if top { c.ink } else { c.line_in(st.line, self.color(st.node)) };
            if self.drops.is_drop(s) {
                pt.circle_filled(p, r * tm::HOVER_HALO, faded(c.selected, DROP_ALPHA));
            } else if self.hover.is_hovered(s) && !here {
                pt.circle_filled(p, r * tm::HOVER_HALO, faded(ring, tm::HOVER_ALPHA));
            }
            let selected = self.selected(vcx, s);
            if here {
                self.paint_you(pt, c, p, r, selected);
            } else {
                let width = (if top { tm::TOP_RING } else { tm::STOP_RING }) * z * grown;
                self.paint_station(pt, c, st.node, shape, (ring, width), selected, alpha);
            }
            if self.matches(st.node) {
                pt.circle_stroke(p, r + tm::FOCUS_GAP, tm::MATCH_RING * z, c.matched);
            }
            if focus == Some(s) {
                pt.circle_stroke(p, r + tm::FOCUS_GAP, tm::FOCUS_WIDTH, c.ink);
            }
            if !names || (!top && self.search_faded(st.node)) {
                continue;
            }
            let size = if top { Size::MapTitle } else { Size::Map };
            let name = if top { self.top_name() } else { tree.map_or("", |t| t.name(st.node)) };
            let (shaped, _) = pt.name_line_in(name, size, faded(c.label, alpha), max);
            let w = f32::from(shaped.width());
            let (gap, h) = (tm::LABEL_GAP, pt.line_height(size));
            // Above the top stands its name, above the "YOU" tag when the tab is there.
            let above = if here { self.tag_top(pt, p, r) } else { shape.top() };
            let (x, y) = match (top, horizontal, st.side) {
                (true, false, _) => (p.x - w / 2.0, above - gap - h / 2.0),
                (true, true, _) => (shape.left() - gap - w, p.y),
                (false, true, _) => (p.x - r, shape.bottom() + gap + h / 2.0),
                (false, false, Side::Before) => (shape.left() - gap - w, p.y),
                (false, false, Side::After) => (shape.right() + gap, p.y),
            };
            pt.line(&shaped, x, y, size);
            let before = !horizontal && !top && st.side == Side::Before;
            let mask = self.tags(st.node);
            // After the name (before it, for names standing left of their station): the tags, then the count.
            let mut end = if before { x } else { x + w };
            if mask != 0 {
                let dots = annotations::dots_width(mask);
                let left = if before { end - m::TAG_GAP - dots } else { end + m::TAG_GAP };
                annotations::paint_dots(pt, left, y, mask, vcx.tag_colors(), c.ground);
                end = if before { left } else { left + dots };
            }
            if (top || here) && st.hidden > 0 {
                let count = filemar_i18n::tn!("metro.more", st.hidden as usize, st.hidden);
                let counted = pt.shape(&count, Size::Small, c.count);
                let cw = f32::from(counted.width());
                let cx = if before { end - tm::COUNT_GAP - cw } else { end + tm::COUNT_GAP };
                pt.line(&counted, cx, y, Size::Small);
                let ch = pt.line_height(Size::Small);
                counts.push((Rect::from_min_size(v2(cx, y - ch / 2.0), v2(cw, ch)), s));
            }
        }
        if travelling && let Some(p) = self.you_screen() {
            let r = self.plan.here().map_or(0.0, |s| self.station_radius(s));
            self.paint_you(pt, c, p, r, false);
        }
        self.paint_tag(pt, c);
    }

    /// A station's circle `shape` in its states: ringed in `ring` (color, width on screen), filled white or (selected)
    /// in the accent color, hollow for a link, gray with a red rim and crossed out without access, with a dashed ring
    /// when cut; at opacity `alpha`.
    #[allow(
        clippy::too_many_arguments,
        reason = "a paint helper gets each value it draws with; a struct for one call site would add nothing"
    )]
    fn paint_station(
        &self,
        pt: &mut Painter,
        c: &MetroColors,
        node: u32,
        shape: Rect,
        ring: (gpui::Rgba, f32),
        selected: bool,
        alpha: f32,
    ) {
        let z = self.camera.zoom;
        let (p, r) = (shape.center(), shape.width() / 2.0);
        let denied = self.flag(node, Node::DENIED);
        let (fill, rim) = match () {
            _ if selected => (c.selected, ring.0),
            _ if denied => (c.denied_fill, c.denied),
            _ if self.flag(node, Node::LINK) => (c.ground, ring.0),
            _ => (c.station, ring.0),
        };
        let width = ring.1;
        if self.cut(node) {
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
        pt.outlined(shape, r, c.you, tm::YOU_RING * self.camera.zoom, ring);
    }

    /// The top station's name: the anchor's folder name, a drive's root as its path.
    pub(super) fn top_name(&self) -> &str {
        let Some(anchor) = self.slot.root() else { return "" };
        anchor.file_name().unwrap_or(anchor.as_os_str()).to_str().unwrap_or("")
    }

    /// The top edge of the "YOU" tag above a station of radius `r` (on screen) at `p`.
    fn tag_top(&self, pt: &Painter, p: V2, r: f32) -> f32 {
        let height = pt.line_height(Size::Map) + tm::YOU_PAD;
        p.y - r * tm::YOU_HALO - tm::YOU_GAP - tm::YOU_POINTER_HEIGHT - height
    }

    /// The "YOU" tag above the tab's station, pointing down at it.
    fn paint_tag(&self, pt: &mut Painter, c: &MetroColors) {
        let (Some(s), Some(p)) = (self.plan.here(), self.you_screen()) else { return };
        let r = self.station_radius(s);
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

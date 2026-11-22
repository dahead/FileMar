//! One frame of the metro map: the plain ground with its faint dot grid, the lines running straight from station to
//! station, the stations (white, ringed in their line's color; the top ringed in ink), their bold names (with the
//! count of subfolders not shown after the top's and the tab's), and the tab's station filled orange with a soft
//! halo under the "YOU" tag. A selected station is filled with the accent color, the one under the pointer gets a
//! soft halo in its line's color, the focused one a focus ring. Only what is in view is drawn; the map is laid out
//! again only when a new tree arrives, the orientation changes, "YOU" moves (the map shows the way to it) or a
//! station unfolds or folds, and then glides into its new layout.

use super::super::FileList;
use super::super::geom::{Rect, V2, v2};
use super::super::text::{Painter, Size, faded};
use crate::shared::Shared;
use crate::theme::metro::{self as tm, MetroColors};
use crate::theme::mix;
use filemar_core::i18n::t;
use filemar_core::metro::{Orientation, Side, StationKind, layout};
use gpui::{Bounds, Context, Hitbox, Pixels, Window};

/// Screen room around the view in which stations and lines are still drawn (names reach out).
const CULL: f32 = 240.0;
/// Opacity of the halo around "YOU".
const HALO: f32 = 0.22;

impl FileList {
    pub(in crate::list) fn paint_metro(
        &mut self,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let area = Rect::from_bounds(bounds);
        (self.body, self.origin) = (area, area.min);
        let resized = self.metro.area.size() != area.size();
        self.metro.area = area;
        self.metro_sync_anchor(cx);
        let horizontal = !Shared::get(cx).settings.metro_vertical;
        let orientation = if horizontal { Orientation::LeftRight } else { Orientation::TopDown };
        let mut colors = MetroColors::new(self.palette);
        if self.inactive {
            colors.selected = mix(colors.selected, colors.label, 0.5);
        }
        let pointer = V2::from_point(window.mouse_position());
        self.pointer.pos = pointer;
        let now = crate::anim::now();
        let travel = crate::anim::duration(tm::TRAVEL, &Shared::get(cx).settings);
        let over = hitbox.is_hovered(window);
        let mut pt = Painter::new(window, cx);
        self.metro_build(&mut pt, orientation, now, travel);
        let moving = self.metro.glide_to(now);
        self.metro_sync_items();
        if !self.metro.map.stations.is_empty() {
            if !self.metro.placed {
                self.metro.fit();
                self.metro.placed = true;
            } else if resized {
                self.metro.clamp_pan();
            }
            self.metro.show_here();
        }
        let free = over && self.metro.input.pressed().is_none();
        self.metro.hovered = if free { self.metro.station_at(pointer) } else { None };
        let old_tip = self.pointer.tip.map(|t| t.1);
        self.pointer.tip = self.metro.hovered.filter(|_| !moving).map(|s| {
            let r = self.metro.station_radius(s);
            let shape = Rect::from_center_size(self.metro.station_screen(s), v2(2.0 * r, 2.0 * r));
            (shape, self.metro.map.stations[s as usize].node)
        });
        let mut counts = std::mem::take(&mut self.metro.counts);
        counts.clear();
        pt.clipped(area, |pt| {
            pt.rect(area, 0.0, colors.ground);
            self.paint_metro_grid(pt, &colors);
            self.paint_metro_lines(pt, &colors);
            self.paint_metro_stations(pt, &colors, &mut counts);
            if self.error.is_some() {
                self.empty_message(pt, area);
            }
        });
        self.metro.counts = counts;
        if self.pointer.tip.map(|t| t.1) != old_tip {
            cx.notify(); // the tooltip target moved (render places it)
        }
        if moving {
            crate::anim::request_frame(window, cx);
        }
        super::input::listen(cx.entity().downgrade(), hitbox, window);
    }

    /// Lays the map out when a new tree arrived, the orientation changed, "YOU" moved or a station unfolded or
    /// folded; a new tree or orientation is fitted to the view anew, the other changes keep the camera and glide
    /// (over `travel` seconds from `now`). "YOU" moving lets the picked stations and the focus go.
    fn metro_build(&mut self, pt: &mut Painter, orientation: Orientation, now: f64, travel: f32) {
        let mt = &self.metro;
        let (Some(anchor), Some(tree)) = (mt.anchor.as_deref(), mt.tree.clone()) else { return };
        let node = Self::metro_node_of(&tree, anchor, &self.folder);
        let key = (mt.trees, orientation, node, mt.folds);
        if mt.built == Some(key) {
            return;
        }
        let fresh = mt.built.is_none_or(|b| (b.0, b.1) != (key.0, key.1));
        let was_here = mt.built.and_then(|b| b.2);
        let horizontal = orientation == Orientation::LeftRight;
        if fresh {
            let max = if horizontal { tm::LABEL_MAX_HORIZONTAL } else { tm::LABEL_MAX };
            self.metro.labels.clear();
            self.metro.labels.extend(
                (0..tree.nodes.len() as u32)
                    .map(|n| tree.name(n).chars().map(|c| pt.glyph_width(c, Size::Map)).sum::<f32>().min(max)),
            );
        }
        let m = tm::metrics(horizontal, pt.line_height(Size::Map));
        let mt = &mut self.metro;
        let map = layout(&tree, &mt.labels, node, &mt.unfolded, orientation, &m);
        let old = std::mem::replace(&mut mt.map, map);
        mt.glide = if fresh {
            None
        } else {
            super::travel::Glide::between(&old, &mt.map, &tree, (was_here, node), now, travel)
        };
        if !fresh && was_here != node {
            mt.picked.clear();
            mt.cursor = None;
        }
        mt.built = Some(key);
        mt.layouts += 1;
        mt.here = node.and_then(|n| mt.map.station_of(n));
        if fresh || was_here != node {
            mt.shown_here = None;
        }
        if fresh {
            mt.placed = false;
        }
    }

    fn paint_metro_grid(&self, pt: &mut Painter, c: &MetroColors) {
        let mt = &self.metro;
        let z = mt.camera.zoom;
        if z < tm::GRID_ZOOM_MIN {
            return;
        }
        let step = tm::GRID * z;
        let start = |pan: f32, min: f32| min + (-(pan * z)).rem_euclid(step);
        let (x0, y0) = (start(mt.camera.pan.x, mt.area.left()), start(mt.camera.pan.y, mt.area.top()));
        let dot = v2(tm::GRID_DOT, tm::GRID_DOT);
        let mut y = y0;
        while y < mt.area.bottom() {
            let mut x = x0;
            while x < mt.area.right() {
                pt.rect(Rect::from_center_size(v2(x, y), dot), tm::GRID_DOT / 2.0, c.grid);
                x += step;
            }
            y += step;
        }
    }

    /// Every line straight from a station to its child.
    fn paint_metro_lines(&self, pt: &mut Painter, c: &MetroColors) {
        let mt = &self.metro;
        let width = (tm::LINE * mt.camera.zoom).max(1.5);
        let view = mt.area.shrink2(v2(-CULL, -CULL));
        for (s, st) in mt.map.stations.iter().enumerate().skip(1) {
            let (a, b) = (mt.station_screen(st.parent), mt.station_screen(s as u32));
            if view.intersects(Rect::from_two_pos(a, b)) {
                pt.polyline(&[a, b], width, c.line(st.line));
            }
        }
    }

    /// The stations with their names and "+n" counts (whose rectangles go into `counts`), then "YOU".
    fn paint_metro_stations(&self, pt: &mut Painter, c: &MetroColors, counts: &mut Vec<(Rect, u32)>) {
        let mt = &self.metro;
        let z = mt.camera.zoom;
        let view = mt.area.shrink2(v2(-CULL, -CULL));
        let names = z >= tm::LABEL_ZOOM_MIN;
        let horizontal = mt.orientation() == Orientation::LeftRight;
        let max = if horizontal { tm::LABEL_MAX_HORIZONTAL } else { tm::LABEL_MAX };
        let tree = mt.tree.as_deref();
        let travelling = mt.travelling();
        let focus = mt.cursor_station().filter(|_| self.keyboard_focus);
        for (s, st) in mt.map.stations.iter().enumerate() {
            let s = s as u32;
            let p = mt.station_screen(s);
            if !view.contains(p) {
                continue;
            }
            let top = st.kind == StationKind::Top;
            // While "YOU" travels, its station waits as a plain one.
            let here = mt.here == Some(s) && !travelling;
            let r = mt.station_radius(s);
            let shape = Rect::from_center_size(p, v2(2.0 * r, 2.0 * r));
            let ring = if top { c.ink } else { c.line(st.line) };
            if mt.hovered == Some(s) && !here {
                pt.circle_filled(p, r * tm::HOVER_HALO, faded(ring, tm::HOVER_ALPHA));
            }
            let fill = if self.metro_selected(s) { c.selected } else { c.station };
            if here {
                self.paint_metro_you(pt, c, p, r, fill != c.station);
            } else {
                let width = if top { tm::TOP_RING } else { tm::STOP_RING } * z;
                pt.outlined(shape, r, fill, width, ring);
            }
            if focus == Some(s) {
                pt.circle_stroke(p, r + tm::FOCUS_GAP, tm::FOCUS_WIDTH, c.ink);
            }
            if !names {
                continue;
            }
            let size = if top { Size::MapTitle } else { Size::Map };
            let name = if top { self.metro_top_name() } else { tree.map_or("", |t| t.name(st.node)) };
            let (shaped, _) = pt.name_line_in(name, size, c.label, max);
            let w = f32::from(shaped.width());
            let (gap, h) = (tm::LABEL_GAP, pt.line_height(size));
            // Above the top stands its name, above the "YOU" tag when the tab is there.
            let above = if here { self.metro_tag_top(pt, p, r) } else { shape.top() };
            let (x, y) = match (top, horizontal, st.side) {
                (true, false, _) => (p.x - w / 2.0, above - gap - h / 2.0),
                (true, true, _) => (shape.left() - gap - w, p.y),
                (false, true, _) => (p.x - r, shape.bottom() + gap + h / 2.0),
                (false, false, Side::Before) => (shape.left() - gap - w, p.y),
                (false, false, Side::After) => (shape.right() + gap, p.y),
            };
            pt.line(&shaped, x, y, size);
            if (top || here) && st.hidden > 0 {
                let count = filemar_core::tn!("metro.more", st.hidden as usize, st.hidden);
                let counted = pt.shape(&count, Size::Small, c.count);
                let cw = f32::from(counted.width());
                let before = !horizontal && !top && st.side == Side::Before;
                let cx = if before { x - tm::COUNT_GAP - cw } else { x + w + tm::COUNT_GAP };
                pt.line(&counted, cx, y, Size::Small);
                let ch = pt.line_height(Size::Small);
                counts.push((Rect::from_min_size(v2(cx, y - ch / 2.0), v2(cw, ch)), s));
            }
        }
        if travelling && let Some(p) = mt.you_screen() {
            let r = mt.here.map_or(0.0, |s| mt.station_radius(s));
            self.paint_metro_you(pt, c, p, r, false);
        }
        self.paint_metro_tag(pt, c);
    }

    /// The station of "YOU" at `p` with radius `r`: filled orange with a white ring (an accent ring when selected)
    /// inside a soft halo.
    fn paint_metro_you(&self, pt: &mut Painter, c: &MetroColors, p: V2, r: f32, selected: bool) {
        let shape = Rect::from_center_size(p, v2(2.0 * r, 2.0 * r));
        pt.circle_filled(p, r * tm::YOU_HALO, faded(c.you, HALO));
        let ring = if selected { c.selected } else { c.station };
        pt.outlined(shape, r, c.you, tm::YOU_RING * self.metro.camera.zoom, ring);
    }

    /// The top station's name: the anchor's folder name, a drive's root as its path.
    pub(super) fn metro_top_name(&self) -> &str {
        let Some(anchor) = self.metro.anchor.as_deref() else { return "" };
        anchor.file_name().unwrap_or(anchor.as_os_str()).to_str().unwrap_or("")
    }

    /// The top edge of the "YOU" tag above a station of radius `r` (on screen) at `p`.
    fn metro_tag_top(&self, pt: &Painter, p: V2, r: f32) -> f32 {
        let height = pt.line_height(Size::Map) + tm::YOU_PAD;
        p.y - r * tm::YOU_HALO - tm::YOU_GAP - tm::YOU_POINTER_HEIGHT - height
    }

    /// The "YOU" tag above the tab's station, pointing down at it.
    fn paint_metro_tag(&self, pt: &mut Painter, c: &MetroColors) {
        let mt = &self.metro;
        let (Some(s), Some(p)) = (mt.here, mt.you_screen()) else { return };
        let r = mt.station_radius(s);
        let line = pt.shape(t("metro.you"), Size::Map, c.you_text);
        let size = v2(f32::from(line.width()) + 2.0 * tm::YOU_PAD, pt.line_height(Size::Map) + tm::YOU_PAD);
        let tip = p.y - r * tm::YOU_HALO - tm::YOU_GAP;
        let bottom = tip - tm::YOU_POINTER_HEIGHT;
        let tag = Rect::from_min_size(v2(p.x - size.x / 2.0, self.metro_tag_top(pt, p, r)), size);
        pt.rect(tag, tm::YOU_RADIUS, c.you);
        let w = tm::YOU_POINTER;
        // The pointer overlaps the tag a little, so no seam shows between them.
        pt.polygon(&[v2(p.x - w, bottom - 1.0), v2(p.x + w, bottom - 1.0), v2(p.x, tip)], c.you);
        pt.line(&line, tag.left() + tm::YOU_PAD, tag.center().y, Size::Map);
    }
}

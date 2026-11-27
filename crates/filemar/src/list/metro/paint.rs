//! One frame of the metro map: the departures board beside it ([`super::board`]), the plain ground with its faint dot
//! grid, the lines running straight from station to station and the stations ([`super::stations`]). A line takes its
//! folder's color where the user gave one; the line to a link is dashed, the one to another file system dashed in
//! gray, the one to a hidden folder or to one the search leaves out faded. Only what is in view is drawn; the map is
//! laid out again only when a new tree arrives, the orientation changes, "YOU" moves (the map shows the way to it)
//! or a station unfolds or folds, and then glides into its new layout.

use super::super::FileList;
use super::super::geom::{Rect, V2, v2};
use super::super::paint::IconCtx;
use super::super::text::{Painter, Size, faded};
use crate::icons::Icons;
use crate::shared::Shared;
use crate::theme::metro::{self as tm, MetroColors};
use crate::theme::{metrics as m, mix};
use filemar_core::metro::{Orientation, layout};
use filemar_core::scape::scan::flags;
use gpui::{BorrowAppContext as _, Bounds, Context, CursorStyle, Hitbox, Pixels, Window};

/// Screen room around the view in which stations and lines are still drawn (names reach out).
pub(super) const CULL: f32 = 240.0;

impl FileList {
    pub(in crate::list) fn paint_metro(
        &mut self,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let whole = Rect::from_bounds(bounds);
        self.views.metro.whole = whole;
        let s = &Shared::get(cx).settings;
        let (horizontal, stripes, board_width) = (!s.metro_vertical, s.alternating_rows, s.metro_board_width);
        let area = self.metro_split(whole, board_width);
        (self.core.body, self.core.origin) = (area, area.min);
        let resized = self.views.metro.area.size() != area.size();
        self.views.metro.area = area;
        self.metro_sync_anchor(cx);
        let orientation = if horizontal { Orientation::LeftRight } else { Orientation::TopDown };
        let mut colors = MetroColors::new(self.core.palette);
        if self.core.inactive {
            colors.selected = mix(colors.selected, colors.label, 0.5);
        }
        let pointer = V2::from_point(window.mouse_position());
        self.core.pointer.pos = pointer;
        let now = crate::anim::now();
        let travel = crate::anim::duration(tm::TRAVEL, &Shared::get(cx).settings);
        let over = hitbox.is_hovered(window);
        let (scale, this) = (window.scale_factor(), cx.entity().downgrade());
        let mut moving = false;
        // The station's tooltip, or (on the board) that of a shortened name.
        let old_tips = (self.views.metro.tip.map(|t| t.1), self.core.pointer.tip.map(|t| t.1));
        self.core.pointer.tip = None;
        Icons::ensure(cx);
        cx.update_global::<Icons, _>(|icons, cx| {
            self.core.icon_generation(icons);
            icons.drop_evicted(window, cx);
            let mut pt = Painter::new(window, cx);
            self.metro_build(&mut pt, orientation, now, travel);
            moving = self.views.metro.glide_to(now);
            self.metro_sync_items();
            self.metro_sync_states(pt.cx);
            if !self.views.metro.map.stations.is_empty() {
                if !self.views.metro.placed {
                    self.views.metro.fit();
                    self.views.metro.placed = true;
                } else if resized {
                    self.views.metro.clamp_pan();
                }
                self.views.metro.show_here();
            }
            let free = over && self.views.metro.input.pressed().is_none() && !self.views.metro.board.busy();
            self.views.metro.hovered =
                if free && area.contains(pointer) { self.views.metro.station_at(pointer) } else { None };
            self.views.metro.tip = self.views.metro.hovered.filter(|_| !moving).map(|s| {
                let r = self.views.metro.station_radius(s);
                let shape = Rect::from_center_size(self.views.metro.station_screen(s), v2(2.0 * r, 2.0 * r));
                (shape, self.views.metro.map.stations[s as usize].node)
            });
            let mut counts = std::mem::take(&mut self.views.metro.counts);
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
            self.views.metro.counts = counts;
            let mut ic = IconCtx { icons, scale, thumbnails: false, palette: self.core.palette };
            self.paint_metro_board(&mut pt, &mut ic, &colors, pointer, over, stripes);
            if ic.icons.take_missed() {
                ic.icons.wait(this.clone());
            }
        });
        if (self.views.metro.tip.map(|t| t.1), self.core.pointer.tip.map(|t| t.1)) != old_tips {
            cx.notify(); // the tooltip target moved (render places it)
        }
        if self.metro_on_divider(pointer) {
            window.set_cursor_style(CursorStyle::ResizeLeftRight, &hitbox);
        }
        if moving || (self.views.metro.board.pressed && self.band_autoscroll()) {
            crate::anim::request_frame(window, cx);
        }
        super::input::listen(cx.entity().downgrade(), hitbox, window);
    }

    /// Lays the map out when a new tree arrived, the orientation changed, "YOU" moved or a station unfolded or
    /// folded; a new map or orientation is fitted to the view anew, the other changes (also a tree changed under
    /// the map) keep the camera and glide (over `travel` seconds from `now`). "YOU" moving lets the picked stations
    /// and the focus go.
    fn metro_build(&mut self, pt: &mut Painter, orientation: Orientation, now: f64, travel: f32) {
        let mt = &*self.views.metro;
        let (Some(anchor), Some(tree)) = (mt.anchor.as_deref(), mt.tree.clone()) else { return };
        let node = Self::metro_node_of(&tree, anchor, &self.core.folder);
        let key = (mt.trees, orientation, node, mt.folds);
        if mt.built == Some(key) {
            return;
        }
        let carried = std::mem::take(&mut self.views.metro.carried);
        let mt = &*self.views.metro;
        let fresh = mt.built.is_none_or(|b| b.1 != key.1 || (b.0 != key.0 && !carried));
        let was_here = mt.built.and_then(|b| b.2);
        let horizontal = orientation == Orientation::LeftRight;
        if mt.built.is_none_or(|b| (b.0, b.1) != (key.0, key.1)) {
            let max = if horizontal { tm::LABEL_MAX_HORIZONTAL } else { tm::LABEL_MAX };
            self.views.metro.labels.clear();
            self.views.metro.labels.extend(
                (0..tree.nodes.len() as u32)
                    .map(|n| tree.name(n).chars().map(|c| pt.glyph_width(c, Size::Map)).sum::<f32>().min(max)),
            );
        }
        let m = tm::metrics(horizontal, pt.line_height(Size::Map));
        let mt = &mut *self.views.metro;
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
        let mt = &*self.views.metro;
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

    /// The opacity of station `s`'s node and of the line to it: a hidden folder and one the search leaves out fade.
    pub(super) fn metro_alpha(&self, node: u32) -> f32 {
        let hidden = if self.metro_hidden(node) { m::HIDDEN_OPACITY } else { 1.0 };
        hidden * if self.metro_search_faded(node) { tm::SEARCH_FADE } else { 1.0 }
    }

    /// Every line straight from a station to its child, then the lines of the stations shrinking away.
    fn paint_metro_lines(&self, pt: &mut Painter, c: &MetroColors) {
        let mt = &*self.views.metro;
        let z = mt.camera.zoom;
        let width = (tm::LINE * z).max(1.5);
        let view = mt.area.shrink2(v2(-CULL, -CULL));
        for (s, st) in mt.map.stations.iter().enumerate().skip(1) {
            let (a, b) = (mt.station_screen(st.parent), mt.station_screen(s as u32));
            if !view.intersects(Rect::from_two_pos(a, b)) {
                continue;
            }
            let foreign = self.metro_flag(st.node, flags::FOREIGN);
            let color = if foreign { c.foreign } else { c.line_in(st.line, self.metro_color(st.node)) };
            let color = faded(color, self.metro_alpha(st.node));
            if foreign || self.metro_flag(st.node, flags::LINK) {
                dashed(pt, a, b, width, color, z);
            } else {
                pt.polyline(&[a, b], width, color);
            }
        }
        for (g, from, share) in mt.ghosts() {
            let p = mt.at(g.d, g.b);
            if view.intersects(Rect::from_two_pos(from, p)) {
                pt.polyline(&[from, p], width * share, faded(c.line(g.line), share));
            }
        }
    }
}

/// A dashed line from `a` to `b` at zoom `z`.
pub(super) fn dashed(pt: &mut Painter, a: V2, b: V2, width: f32, color: gpui::Rgba, z: f32) {
    let d = b - a;
    let len = (d.x * d.x + d.y * d.y).sqrt();
    if len <= 0.0 {
        return;
    }
    let dir = d * (1.0 / len);
    let (dash, step) = (tm::DASH * z, (tm::DASH + tm::DASH_GAP) * z);
    let mut t = 0.0;
    while t < len {
        let e = (t + dash).min(len);
        pt.polyline(&[a + dir * t, a + dir * e], width, color);
        t += step.max(1.0);
    }
}

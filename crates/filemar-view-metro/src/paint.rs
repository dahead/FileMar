//! One frame of the metro map: the departures board beside it ([`super::board`]), the plain ground with its faint dot
//! grid, the lines running straight from station to station and the stations ([`super::stations`]). A line takes its
//! folder's color where the user gave one; the line to a link is dashed, the one to another file system dashed in
//! gray, the one to a hidden folder or to one the search leaves out faded. Only what is in view is drawn; the map is
//! laid out again only when a new tree arrives, the orientation changes, "YOU" moves (the map shows the way to it)
//! or a station unfolds or folds, and then glides into its new layout.

use super::geo::Geo;
use super::input::Press;
use super::pick::StationItems;
use super::states::{self, MapTree, Search, SearchKey, States};
use super::travel::YouMove;
use super::{Metro, Slot, node_of};
use crate::model::{StationId, layout};
use crate::theme::{self as tm, MetroColors};
use filemar_fs::tree::{NodeFlag, NodeId};
use filemar_ui_base::axis::Orientation;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Painter, Size, faded};
use filemar_ui_base::theme::{metrics as m, mix};
use filemar_view::core::ItemRef;
use filemar_view::view_cx::ViewMut;
use filemar_view::view_host::with_icons;
use filemar_view::view_parts::{DropState, Hover};
use gpui::App;
use gpui::{Hitbox, Window};

/// Screen room around the view in which stations and lines are still drawn (names reach out).
pub(super) const CULL: f32 = 240.0;

/// What the map's frame leaves for the board painted beside it.
pub(crate) struct MapFrame {
    pub(crate) colors: MetroColors,
    /// The map glides into a new layout: more frames follow.
    pub(crate) moving: bool,
    /// The station whose tooltip shows now.
    pub(crate) tip: Option<NodeId>,
    /// The station whose tooltip showed, and the list's tooltip (a shortened name on the board), before this frame.
    pub(crate) old_tip: Option<NodeId>,
    pub(crate) old_list_tip: Option<ItemRef>,
}

/// What a frame of the map paints from: its geometry and the stations' states, read-only, made once the frame's
/// changes are done.
pub(super) struct Scene<'a> {
    pub(super) geo: Geo<'a>,
    pub(super) slot: &'a Slot,
    pub(super) states: &'a States,
    pub(super) search: &'a Search,
    pub(super) stations: &'a StationItems,
    pub(super) hover: &'a Hover<StationId, NodeId>,
    pub(super) drops: &'a DropState<StationId, Press>,
    /// The station with the keyboard focus, while the keyboard is on the map.
    pub(super) focus: Option<StationId>,
}

impl Metro {
    /// Paints the map into `area` (the view without the board) and keeps it fitting the tab's folder.
    pub(super) fn paint_map(
        &mut self,
        vcx: &mut ViewMut<'_>,
        area: Rect,
        hitbox: &Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) -> MapFrame {
        let orientation = super::PREFS.get(&vcx.host().settings(cx).views).orientation;
        vcx.core.viewport_mut().set_body(area);
        vcx.core.viewport_mut().set_origin(area.min);
        let resized = self.counts.area().size() != area.size();
        self.counts.set_area(area);
        self.sync_anchor(vcx, cx);
        let mut colors = MetroColors::new(vcx.core.palette());
        if vcx.core.viewport().inactive() {
            colors.selected = mix(colors.selected, colors.label, 0.5);
        }
        let pointer = V2::from_point(window.mouse_position());
        vcx.core.pointer_mut().pos = pointer;
        let now = filemar_ui_base::anim::now();
        let travel = filemar_ui_base::anim::duration(tm::TRAVEL, vcx.host().settings(cx));
        let over = hitbox.is_hovered(window);
        let mut moving = false;
        let old_tip = self.hover.tip().map(|t| t.1);
        // The station's tooltip, or (on the board) that of a shortened name.
        let old_list_tip = vcx.core.pointer_mut().tip.take().map(|t| t.1);
        with_icons(vcx.host(), cx, |icons, cx| {
            vcx.core.icon_generation(icons);
            icons.drop_evicted(window, cx);
            let mut pt = Painter::new(window, cx);
            self.build(vcx, &mut pt, orientation, now, travel);
            moving = self.travel.advance(now);
            self.stations.sync(&self.plan, self.slot.get(), vcx.core);
            if let (Some(anchor), Some(tree)) = (self.slot.root(), self.slot.get()) {
                self.states.sync(vcx, pt.cx, MapTree { anchor, tree, arrival: self.slot.arrivals() });
                let key = SearchKey { tree: self.slot.arrivals(), layout: self.plan.layouts() };
                self.search.sync(vcx.status().find_query, tree, self.plan.map(), key);
            }
            if !self.plan.map().stations.is_empty() {
                let bounds = self.geo().bounds();
                if !self.camera.placed {
                    self.camera.fit(area, bounds, self.plan.orientation());
                    self.camera.placed = true;
                } else if resized {
                    self.camera.clamp_pan(area, bounds);
                }
                // Scrolls "YOU" into view (once per station it moves to).
                if let Some(s) = self.plan.here().filter(|&s| self.camera.shown_here != Some(s)) {
                    self.camera.shown_here = Some(s);
                    let w = self.geo().place(s);
                    self.camera.reveal(area, bounds, w);
                }
            }
            let geo = self.geo();
            let free = over && self.drops.press().is_none() && !self.board.busy();
            let hovered = if free && area.contains(pointer) { geo.station_at(pointer) } else { None };
            let tip = hovered.filter(|_| !moving).and_then(|s| {
                let r = geo.station_radius(s);
                let shape = Rect::from_center_size(geo.station_screen(s), v2(2.0 * r, 2.0 * r));
                Some((shape, self.plan.map()[s].node?))
            });
            self.hover.set(hovered, tip);
            let mut counts = self.counts.take_hits();
            counts.clear();
            let keyboard = vcx.core.viewport().keyboard_focus() && !self.board.focus;
            let scene = Scene {
                geo: self.geo(),
                slot: &self.slot,
                states: &self.states,
                search: &self.search,
                stations: &self.stations,
                hover: &self.hover,
                drops: &self.drops,
                focus: self.plan.station(self.picks.cursor()).filter(|_| keyboard),
            };
            pt.clipped(area, |pt| {
                pt.rect(area, 0.0, colors.ground);
                scene.paint_grid(pt, &colors);
                scene.paint_lines(pt, &colors);
                scene.paint_stations(&vcx.read(), pt, &colors, &mut counts);
                if vcx.status().read_failed {
                    vcx.empty_message(pt, area);
                }
            });
            self.counts.put_hits(counts);
        });
        MapFrame { colors, moving, tip: self.hover.tip().map(|t| t.1), old_tip, old_list_tip }
    }

    /// Lays the map out when a new tree arrived, the orientation changed, "YOU" moved or a station unfolded or
    /// folded; a new map or orientation is fitted to the view anew, the other changes (also a tree changed under
    /// the map) keep the camera and glide (over `travel` seconds from `now`). "YOU" moving lets the picked stations
    /// and the focus go.
    fn build(&mut self, vcx: &mut ViewMut<'_>, pt: &mut Painter, orientation: Orientation, now: f64, travel: f32) {
        let (Some(anchor), Some(tree)) = (self.slot.root(), self.slot.model().cloned()) else { return };
        let node = node_of(&tree, anchor, vcx.core.folder());
        let key = self.plan.key(self.slot.arrivals(), orientation, node);
        let built = self.plan.built();
        if built == Some(key) {
            return;
        }
        let carried = self.travel.take_carried();
        let fresh = built.is_none_or(|b| b.orientation != key.orientation || (b.tree != key.tree && !carried));
        let was_here = built.and_then(|b| b.here);
        if !built.is_some_and(|b| b.same_labels(key)) {
            let max = tm::label_max(orientation);
            let labels = self.plan.labels_mut();
            labels.clear();
            labels.extend(
                tree.ids().map(|n| tree.name(n).chars().map(|c| pt.glyph_width(c, Size::Map)).sum::<f32>().min(max)),
            );
        }
        let m = tm::metrics(orientation, pt.line_height(Size::Map));
        let map = layout(&tree, self.plan.labels(), node, self.plan.unfolded(), orientation, &m);
        let old = self.plan.set_map(key, map);
        self.travel.set_glide(if fresh {
            None
        } else {
            super::travel::Glide::between(
                &old,
                self.plan.map(),
                &tree,
                YouMove { from: was_here, to: node },
                now,
                travel,
            )
        });
        if !fresh && was_here != node {
            self.stations.clear_picked();
            self.picks.set_cursor(None);
        }
        if fresh || was_here != node {
            self.camera.shown_here = None;
        }
        if fresh {
            self.camera.placed = false;
        }
    }
}

impl Scene<'_> {
    fn paint_grid(&self, pt: &mut Painter, c: &MetroColors) {
        let (camera, area) = (self.geo.camera, self.geo.area);
        let z = camera.zoom;
        if z < tm::GRID_ZOOM_MIN {
            return;
        }
        let step = tm::GRID * z;
        let start = |pan: f32, min: f32| min + (-(pan * z)).rem_euclid(step);
        let (x0, y0) = (start(camera.pan.x, area.left()), start(camera.pan.y, area.top()));
        let dot = v2(tm::GRID_DOT, tm::GRID_DOT);
        let mut y = y0;
        while y < area.bottom() {
            let mut x = x0;
            while x < area.right() {
                pt.rect(Rect::from_center_size(v2(x, y), dot), tm::GRID_DOT / 2.0, c.grid);
                x += step;
            }
            y += step;
        }
    }

    /// Whether node `node` carries the scan's flag `flag`.
    pub(super) fn flag(&self, node: NodeId, flag: NodeFlag) -> bool {
        states::flag(self.slot.get(), node, flag)
    }

    /// The opacity of station `s`'s node and of the line to it: a hidden folder and one the search leaves out fade.
    pub(super) fn alpha(&self, node: NodeId) -> f32 {
        let hidden = if states::hidden(self.slot.get(), node) { m::HIDDEN_OPACITY } else { 1.0 };
        hidden * if self.search.faded(node) { tm::SEARCH_FADE } else { 1.0 }
    }

    /// Every line straight from a station to its child, then the lines of the stations shrinking away.
    fn paint_lines(&self, pt: &mut Painter, c: &MetroColors) {
        let geo = &self.geo;
        let z = geo.camera.zoom;
        let width = (tm::LINE * z).max(1.5);
        let view = geo.area.shrink2(v2(-CULL, -CULL));
        for (s, st) in geo.plan.map().iter() {
            let Some(parent) = st.parent else { continue };
            let (a, b) = (geo.station_screen(parent), geo.station_screen(s));
            let Some(node) = st.node.filter(|_| view.intersects(Rect::from_two_pos(a, b))) else {
                continue;
            };
            let foreign = self.flag(node, NodeFlag::Foreign);
            let color = if foreign { c.foreign } else { c.line_in(st.line, self.states.color(node)) };
            let color = faded(color, self.alpha(node));
            if foreign || self.flag(node, NodeFlag::Link) {
                dashed(pt, a, b, width, color, z);
            } else {
                pt.polyline(&[a, b], width, color);
            }
        }
        for (g, from, share) in geo.ghosts() {
            let p = geo.at(g.at);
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

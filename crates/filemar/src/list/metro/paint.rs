//! One frame of the metro map: the plain ground with its faint dot grid, the lines (those off the way to "YOU" mixed
//! into the ground, the "+n" spurs dashed), the crossbars at the line ends, the stations (a circle, or a pill where
//! lines of several colors leave), their labels and the "YOU" tag. Only what is in view is drawn; the map is laid
//! out again only when a new tree arrives or the orientation changes.

use super::super::FileList;
use super::super::geom::{Rect, V2, v2};
use super::super::text::{Painter, Size};
use crate::shared::Shared;
use crate::theme::metro::{self as tm, MetroColors};
use filemar_core::i18n::t;
use filemar_core::metro::{Orientation, Side, StationKind, layout};
use filemar_core::scape::scan::NONE;
use gpui::{Bounds, Context, Hitbox, Pixels, Rgba, Window};

/// Screen room around the view in which stations and lines are still drawn (labels and pills reach out).
const CULL: f32 = 240.0;
/// Dashes of a "+n" spur: drawn and left out (pixels at zoom 1).
const DASH: f32 = 7.0;
const DASH_GAP: f32 = 5.0;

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
        let horizontal = Shared::get(cx).settings.metro_horizontal;
        let orientation = if horizontal { Orientation::LeftRight } else { Orientation::TopDown };
        let colors = MetroColors::new(self.palette);
        let pointer = V2::from_point(window.mouse_position());
        self.pointer.pos = pointer;
        if self.pointer.tip.take().is_some() {
            cx.notify();
        }
        let mut pt = Painter::new(window, cx);
        if let Some(tree) = self.metro.tree.clone()
            && self.metro.built != Some((self.metro.trees, orientation))
        {
            let max = if horizontal { tm::LABEL_MAX_HORIZONTAL } else { tm::LABEL_MAX };
            self.metro.labels.clear();
            self.metro.labels.extend(
                (0..tree.nodes.len() as u32)
                    .map(|n| tree.name(n).chars().map(|c| pt.glyph_width(c, Size::Body)).sum::<f32>().min(max)),
            );
            let m = tm::metrics(horizontal, pt.line_height(Size::Body));
            self.metro.map = layout(&tree, &self.metro.labels, orientation, &m);
            self.metro.built = Some((self.metro.trees, orientation));
            (self.metro.placed, self.metro.shown_here, self.metro.here) = (false, None, None);
        }
        self.metro_find_here();
        if !self.metro.map.stations.is_empty() {
            if !self.metro.placed {
                self.metro.fit();
                self.metro.placed = true;
            } else if resized {
                self.metro.clamp_pan();
            }
            self.metro.show_here();
        }
        pt.clipped(area, |pt| {
            pt.rect(area, 0.0, colors.ground);
            self.paint_metro_grid(pt, &colors);
            self.paint_metro_lines(pt, &colors);
            self.paint_metro_stations(pt, &colors);
            if self.error.is_some() {
                self.empty_message(pt, area);
            }
        });
        super::input::listen(cx.entity().downgrade(), hitbox, window);
    }

    /// Finds the station of the tab's folder and the way to it from the top.
    fn metro_find_here(&mut self) {
        let mt = &self.metro;
        let (Some(anchor), Some(tree)) = (mt.anchor.as_deref(), mt.tree.as_deref()) else { return };
        let here = Self::metro_node_of(tree, anchor, &self.folder).and_then(|node| mt.map.station_of(node));
        if here == mt.here && mt.on_way.len() == mt.map.stations.len() {
            return;
        }
        let mt = &mut self.metro;
        mt.here = here;
        mt.on_way.clear();
        mt.on_way.resize(mt.map.stations.len(), false);
        let mut s = here.unwrap_or(NONE);
        while s != NONE {
            mt.on_way[s as usize] = true;
            s = mt.map.stations[s as usize].parent;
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

    /// The lines: the "+n" spurs first, then the muted ones, the way to "YOU" on top; and the line ends.
    fn paint_metro_lines(&mut self, pt: &mut Painter, c: &MetroColors) {
        let z = self.metro.camera.zoom;
        let width = (tm::LINE * z).max(1.5);
        let view = self.metro.area.shrink2(v2(-CULL, -CULL));
        let mut points = std::mem::take(&mut self.metro.points);
        let mt = &self.metro;
        let way = |s: usize| mt.on_way.get(s).copied().unwrap_or(false) || mt.here.is_none();
        for pass in 0..3 {
            for (s, st) in mt.map.stations.iter().enumerate().skip(1) {
                let more = matches!(st.kind, StationKind::More(_));
                let lit = way(s);
                if (pass == 0) != more || (pass == 2) != (lit && !more) {
                    continue;
                }
                points.clear();
                points.extend(mt.map.route(s as u32).iter().map(|p| mt.at(p[0], p[1])));
                if !points.iter().any(|&p| view.contains(p)) {
                    continue;
                }
                if more {
                    dashed(pt, &points, width * 0.6, c.more, z);
                    continue;
                }
                let color = c.line(st.line, !lit);
                pt.polyline(&points, width, color);
                if st.kind == StationKind::Terminus && points.len() >= 2 {
                    let (a, b) = (points[points.len() - 2], points[points.len() - 1]);
                    let d = b - a;
                    let len = (d.x * d.x + d.y * d.y).sqrt().max(1e-3);
                    let u = d * (1.0 / len);
                    let n = v2(-u.y, u.x);
                    let end = b + u * ((st_radius(st.kind) + tm::CAP_GAP) * z);
                    pt.polyline(&[b, end], width, color);
                    let half = n * (tm::CAP * z / 2.0);
                    pt.polyline(&[end - half, end + half], width, color);
                }
            }
        }
        self.metro.points = points;
    }

    fn paint_metro_stations(&self, pt: &mut Painter, c: &MetroColors) {
        let mt = &self.metro;
        let z = mt.camera.zoom;
        let view = mt.area.shrink2(v2(-CULL, -CULL));
        let labels = z >= tm::LABEL_ZOOM_MIN;
        let horizontal = mt.orientation() == Orientation::LeftRight;
        let line_h = pt.line_height(Size::Body);
        let max = if horizontal { tm::LABEL_MAX_HORIZONTAL } else { tm::LABEL_MAX };
        let tree = mt.tree.as_deref();
        for (s, st) in mt.map.stations.iter().enumerate() {
            let p = mt.at(st.d, st.b);
            if !view.contains(p) {
                continue;
            }
            let r = st_radius(st.kind) * z;
            let shape = self.metro_station_rect(s as u32);
            let more = matches!(st.kind, StationKind::More(_));
            let (fill, border) = if more { (c.ground, c.more) } else { (c.station, c.outline) };
            let outline = (tm::OUTLINE * z).max(1.5) * if more { 0.7 } else { 1.0 };
            pt.outlined(shape, r, fill, outline, border);
            if !labels {
                continue;
            }
            let more_text;
            let (text, color) = match st.kind {
                StationKind::More(n) => {
                    more_text = filemar_core::tn!("metro.more", n as usize, n);
                    (more_text.as_str(), c.more)
                }
                _ if st.node == 0 => (self.metro_top_name(), c.label),
                _ => (tree.map_or("", |t| t.name(st.node)), c.label),
            };
            let (line, _) = pt.name_line(text, color, max);
            let w = f32::from(line.width());
            let gap = tm::LABEL_GAP;
            let (x, y) = match (st.kind, horizontal, st.side) {
                (StationKind::Top, false, _) => (p.x - w / 2.0, shape.top() - gap - line_h / 2.0),
                (StationKind::Top, true, _) => (shape.left() - gap - w, p.y),
                (_, true, _) => (p.x - r, shape.bottom() + gap + line_h / 2.0),
                (_, false, Side::Before) => (shape.left() - gap - w, p.y),
                (_, false, Side::After) => (shape.right() + gap, p.y),
            };
            pt.line(&line, x, y, Size::Body);
        }
        self.paint_metro_here(pt, c);
    }

    /// The station's circle or pill on screen.
    fn metro_station_rect(&self, s: u32) -> Rect {
        let mt = &self.metro;
        let st = &mt.map.stations[s as usize];
        let r = st_radius(st.kind) * mt.camera.zoom;
        let (a, b) = (mt.at(st.d, st.b + st.span.0), mt.at(st.d, st.b + st.span.1));
        Rect::from_min_max(v2(a.x.min(b.x) - r, a.y.min(b.y) - r), v2(a.x.max(b.x) + r, a.y.max(b.y) + r))
    }

    /// The top station's name: the anchor's folder name, a drive's root as its path.
    fn metro_top_name(&self) -> &str {
        let Some(anchor) = self.metro.anchor.as_deref() else { return "" };
        anchor.file_name().unwrap_or(anchor.as_os_str()).to_str().unwrap_or("")
    }

    /// The "YOU" tag beside the tab's station, on the side away from its label, and a ring around the station.
    fn paint_metro_here(&self, pt: &mut Painter, c: &MetroColors) {
        let mt = &self.metro;
        let Some(s) = mt.here else { return };
        let st = &mt.map.stations[s as usize];
        let shape = self.metro_station_rect(s);
        let ring = tm::YOU_RING * 2.0;
        let grown = Rect::from_min_max(shape.min - v2(ring, ring), shape.max + v2(ring, ring));
        pt.stroke(grown, grown.height().min(grown.width()) / 2.0, tm::YOU_RING, c.you);
        let text = t("metro.you");
        let line = pt.shape(text, Size::Small, c.you_text);
        let size = v2(f32::from(line.width()) + 2.0 * tm::YOU_PAD, pt.line_height(Size::Small) + tm::YOU_PAD);
        let p = mt.at(st.d, st.b);
        let horizontal = mt.orientation() == Orientation::LeftRight;
        let min = match (horizontal, st.side, st.kind) {
            (true, ..) => v2(p.x - size.x / 2.0, grown.top() - tm::YOU_GAP - size.y),
            (false, Side::Before, k) if k != StationKind::Top => v2(grown.right() + tm::YOU_GAP, p.y - size.y / 2.0),
            (false, ..) => v2(grown.left() - tm::YOU_GAP - size.x, p.y - size.y / 2.0),
        };
        let tag = Rect::from_min_size(min, size);
        pt.rect(tag, tm::YOU_RADIUS, c.you);
        pt.line(&line, tag.left() + tm::YOU_PAD, tag.center().y, Size::Small);
    }
}

/// The radius of a station of `kind` at zoom 1.
fn st_radius(kind: StationKind) -> f32 {
    match kind {
        StationKind::Top | StationKind::Interchange => tm::INTERCHANGE_RADIUS,
        _ => tm::STOP_RADIUS,
    }
}

/// `points` as a dashed line.
fn dashed(pt: &mut Painter, points: &[V2], width: f32, color: Rgba, zoom: f32) {
    let (on, off) = (DASH * zoom, DASH_GAP * zoom);
    let mut left = on;
    let mut drawing = true;
    for w in points.windows(2) {
        let (mut a, b) = (w[0], w[1]);
        let mut len = ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt();
        while len > 1e-3 {
            let step = left.min(len);
            let next = a + (b - a) * (step / len);
            if drawing {
                pt.polyline(&[a, next], width, color);
            }
            (a, len, left) = (next, len - step, left - step);
            if left <= 1e-3 {
                drawing = !drawing;
                left = if drawing { on } else { off };
            }
        }
    }
}

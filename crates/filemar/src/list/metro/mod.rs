//! The metro map view of the list (`ViewMode::Metro`, layout in core `metro`): the folder tree as a transit network
//! map. The tab's folder becomes the map's top station (the anchor) when the view comes in; browsing to a folder on
//! the map keeps the map and moves the "YOU" tag there, browsing anywhere else (also to the anchor's parent) makes
//! that folder the new top. The anchor's subtree is read on a worker ([`scan`]); server folders, search results and
//! virtual folders show only their subfolders from the list. [`paint`] draws a frame, [`input`] handles the mouse
//! (wheel scrolls, Shift+wheel sideways, Ctrl+wheel zooms around the pointer, dragging the ground pans, a double
//! click on a station goes there, a middle click opens it in a new tab).

mod input;
mod paint;
mod scan;

use super::FileList;
use super::geom::{Rect, V2, v2};
use crate::shared::Shared;
use crate::theme::metro as tm;
use filemar_core::metro::{Map, Orientation};
use filemar_core::scape::scan::{NONE, Tree};
use filemar_core::settings::ViewMode;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Where the map lies on screen: world coordinates (the layout's depth and breadth turned per orientation) shown
/// from `pan` (the world point at the area's top left corner) at `zoom`.
#[derive(Clone, Copy)]
struct Camera {
    pan: V2,
    zoom: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Camera { pan: v2(0.0, 0.0), zoom: 1.0 }
    }
}

#[derive(Default)]
pub(super) struct Metro {
    /// The map's top folder, and the tree read below it (`None` while it is read).
    anchor: Option<PathBuf>,
    tree: Option<Arc<Tree>>,
    scan: scan::ScanState,
    /// Counts the trees that arrived; the map is laid out for one of them and an orientation.
    trees: u64,
    built: Option<(u64, Orientation)>,
    map: Map,
    /// The width of every node's label as drawn.
    labels: Vec<f32>,
    /// The station of the tab's folder ("YOU"), and which stations lie on the way to it from the top.
    here: Option<u32>,
    on_way: Vec<bool>,
    camera: Camera,
    /// The camera is set for the map built last (a new map is fitted to the view).
    placed: bool,
    /// The station "YOU" was last scrolled into view for.
    shown_here: Option<u32>,
    area: Rect,
    input: input::InputState,
    /// Scratch: a line's points on screen.
    points: Vec<V2>,
}

impl Metro {
    fn orientation(&self) -> Orientation {
        self.built.map_or(Orientation::LeftRight, |b| b.1)
    }

    /// World point of layout point `(d, b)`.
    fn world(&self, d: f32, b: f32) -> V2 {
        match self.orientation() {
            Orientation::TopDown => v2(b, d),
            Orientation::LeftRight => v2(d, b),
        }
    }

    fn screen(&self, w: V2) -> V2 {
        self.area.min + (w - self.camera.pan) * self.camera.zoom
    }

    fn to_world(&self, p: V2) -> V2 {
        self.camera.pan + (p - self.area.min) * (1.0 / self.camera.zoom)
    }

    /// Screen point of layout point `(d, b)`.
    fn at(&self, d: f32, b: f32) -> V2 {
        self.screen(self.world(d, b))
    }

    /// The map's extent in world coordinates (labels included).
    fn bounds(&self) -> Rect {
        let m = &self.map;
        let before = tm::INTERCHANGE_RADIUS + tm::LABEL_GAP + tm::LABEL_MAX;
        let (b0, b1) = m.breadth;
        let (a, b) =
            (self.world(-before, b0), self.world(m.depth() + tm::INTERCHANGE_RADIUS + tm::CAP_GAP + tm::CAP, b1));
        Rect::from_two_pos(a, b)
    }

    /// Fits a new map to the view: as large as fits (between the zoom limits), its top station at the top (left to
    /// right: at the left), across centered where the map fits, else on the top station.
    fn fit(&mut self) {
        let b = self.bounds();
        let room = self.area.size() - v2(2.0 * tm::MARGIN, 2.0 * tm::MARGIN);
        let zoom = (room.x / b.width().max(1.0)).min(room.y / b.height().max(1.0)).clamp(tm::ZOOM_MIN, 1.0);
        self.camera.zoom = zoom;
        let view = self.area.size() * (1.0 / zoom);
        let margin = tm::MARGIN / zoom;
        let center = |lo: f32, hi: f32, view: f32| if hi - lo <= view { (lo + hi - view) / 2.0 } else { -view / 2.0 };
        self.camera.pan = match self.orientation() {
            Orientation::TopDown => v2(center(b.left(), b.right(), view.x), b.top() - margin),
            Orientation::LeftRight => v2(b.left() - margin, center(b.top(), b.bottom(), view.y)),
        };
    }

    /// Keeps some of the map in view.
    fn clamp_pan(&mut self) {
        let b = self.bounds();
        let view = self.area.size() * (1.0 / self.camera.zoom);
        let keep = tm::MARGIN * 2.0 / self.camera.zoom;
        let pan = &mut self.camera.pan;
        pan.x = pan.x.clamp(b.left() - view.x + keep, (b.right() - keep).max(b.left() - view.x + keep));
        pan.y = pan.y.clamp(b.top() - view.y + keep, (b.bottom() - keep).max(b.top() - view.y + keep));
    }

    /// Zooms by `factor` around screen point `at`.
    fn zoom_at(&mut self, factor: f32, at: V2) {
        let before = self.to_world(at);
        self.camera.zoom = (self.camera.zoom * factor).clamp(tm::ZOOM_MIN, tm::ZOOM_MAX);
        self.camera.pan = before - (at - self.area.min) * (1.0 / self.camera.zoom);
        self.clamp_pan();
    }

    /// Scrolls "YOU" into view (once per station it moves to).
    fn show_here(&mut self) {
        let Some(s) = self.here.filter(|&s| self.shown_here != Some(s)) else { return };
        self.shown_here = Some(s);
        let st = self.map.stations[s as usize];
        let p = self.at(st.d, st.b);
        if !self.area.shrink2(v2(tm::MARGIN, tm::MARGIN)).contains(p) {
            let w = self.world(st.d, st.b);
            self.camera.pan = w - self.area.size() * (0.5 / self.camera.zoom);
            self.clamp_pan();
        }
    }

    /// The station under screen point `p`.
    fn station_at(&self, p: V2) -> Option<u32> {
        let z = self.camera.zoom;
        let m = tm::metrics(self.orientation() == Orientation::LeftRight, 0.0);
        self.map.stations.iter().enumerate().find_map(|(i, st)| {
            let r = st.radius(&m);
            let a = self.at(st.d, st.b + st.span.0);
            let b = self.at(st.d, st.b + st.span.1);
            let grow = r * z + tm::HIT_SLACK;
            let hit = Rect::from_min_max(
                v2(a.x.min(b.x) - grow, a.y.min(b.y) - grow),
                v2(a.x.max(b.x) + grow, a.y.max(b.y) + grow),
            );
            hit.contains(p).then_some(i as u32)
        })
    }
}

impl FileList {
    pub(super) fn is_metro(&self) -> bool {
        self.mode == ViewMode::Metro
    }

    /// The view was switched to the metro map: the tab's folder becomes its top.
    pub(super) fn metro_entered(&mut self) {
        self.metro.anchor = None;
    }

    /// One zoom step around the middle of the view (Ctrl+Plus, Ctrl+Minus).
    pub(super) fn metro_zoom(&mut self, larger: bool, cx: &mut gpui::Context<Self>) {
        let factor = if larger { tm::ZOOM_STEP } else { 1.0 / tm::ZOOM_STEP };
        let center = self.metro.area.center();
        self.metro.zoom_at(factor, center);
        cx.notify();
    }

    /// The path of tree node `node` below the anchor.
    fn metro_path(&self, node: u32) -> Option<PathBuf> {
        let (anchor, tree) = (self.metro.anchor.as_ref()?, self.metro.tree.as_deref()?);
        let mut chain = Vec::new();
        let mut n = node;
        while n != 0 && n != NONE {
            chain.push(n);
            n = tree.nodes[n as usize].parent;
        }
        let mut path = anchor.clone();
        for &n in chain.iter().rev() {
            path.push(tree.os_name(n));
        }
        Some(path)
    }

    /// The tree node of `path` (the anchor or a folder below it), if read.
    fn metro_node_of(tree: &Tree, anchor: &Path, path: &Path) -> Option<u32> {
        let mut node = 0;
        for part in path.strip_prefix(anchor).ok()?.iter() {
            let n = &tree.nodes[node as usize];
            let dirs = n.first + n.files..n.first + n.files + n.dirs;
            node = dirs.into_iter().find(|&c| tree.os_name(c) == part)?;
        }
        Some(node)
    }

    /// Keeps the anchor fitting the tab's folder (each paint): a folder on the map keeps it, any other becomes the
    /// new top; the tree of a folder that is not scanned follows the list.
    fn metro_sync_anchor(&mut self, cx: &gpui::App) {
        let local = self.search.is_none() && self.has_local_items();
        let hidden = Shared::get(cx).settings.show_hidden;
        let keep = match (&self.metro.anchor, &self.metro.tree) {
            (Some(a), _) if !local => *a == self.folder,
            (Some(a), None) => self.folder.starts_with(a),
            (Some(a), Some(tree)) => Self::metro_node_of(tree, a, &self.folder)
                .is_some_and(|node| node == 0 || self.metro.map.station_of(node).is_some()),
            (None, _) => false,
        };
        if !keep || !self.metro.scan.fits(local, hidden, self.load_generation) {
            self.metro.anchor = Some(self.folder.clone());
            self.metro.tree = None;
            self.metro.here = None;
            self.metro_scan(local, hidden);
        }
    }
}

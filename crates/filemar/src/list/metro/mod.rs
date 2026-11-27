//! The metro map view of the list (`ViewMode::Metro`, layout in core `metro`): the folder tree as a transit network
//! map. The tab's folder becomes the map's top station (the anchor) when the view comes in; browsing to a folder below
//! it (as deep as it was read) keeps the top, the map then shows the way there with the "YOU" tag, browsing anywhere
//! else (also to the anchor's parent) makes that folder the new top. The anchor's subtree is read on a worker
//! ([`scan`]); server folders, search results and virtual folders show only their subfolders from the list.
//! [`paint`] draws a frame, [`input`] handles the mouse
//! (a click selects a station or unfolds a "+n", the wheel scrolls, Shift+wheel sideways, Ctrl+wheel zooms around
//! the pointer, dragging pans, a double click on a station goes there, a middle click opens it in a new tab),
//! [`keys`] the keyboard, [`pick`] what a station stands for (a list item or a picked scanned folder), its tooltip
//! and folding, [`travel`] the stations gliding and "YOU" travelling when the map changes its layout, [`board`] the
//! departures board with the tab's items beside the map, [`states`] the stations' states (cut, folder colors, tags)
//! and the search, [`live`] the watcher's changes and new scans of the same map.

mod board;
mod input;
mod keys;
mod list_view;
mod live;
mod paint;
mod pick;
mod scan;
mod states;
mod stations;
mod travel;
pub(in crate::list) use list_view::MetroView;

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
    /// Counts the trees that arrived; the map is laid out for one of them, an orientation and the node of "YOU".
    trees: u64,
    built: Option<(u64, Orientation, Option<u32>, u64)>,
    map: Map,
    /// Counts the layouts made (the list items of the stations are found again for a new one).
    layouts: u64,
    /// The width of every node's label as drawn.
    labels: Vec<f32>,
    /// The station of the tab's folder ("YOU").
    here: Option<u32>,
    camera: Camera,
    /// The camera is set for the map built last (a new map is fitted to the view).
    placed: bool,
    /// The station "YOU" was last scrolled into view for.
    shown_here: Option<u32>,
    area: Rect,
    input: input::InputState,
    /// The folders (tree nodes) that show all their subfolders, and a count of their changes.
    unfolded: Vec<u32>,
    folds: u64,
    /// The picked stations' folders (tree nodes), and the keyboard focus's.
    picked: Vec<u32>,
    cursor: Option<u32>,
    /// The station under the pointer.
    hovered: Option<u32>,
    /// The list item of every station (`NONE`: not one of the list's items), and what it was found for.
    items: Vec<u32>,
    items_key: Option<(u64, u64, u64, u64)>,
    /// The "+n" counts on screen (the last frame's), with their stations.
    counts: Vec<(Rect, u32)>,
    /// The change from the last layout to this one, and its eased progress in this frame (1: done).
    glide: Option<travel::Glide>,
    t: f32,
    /// The tree changed under the map (the same anchor read again or changed by the watcher): the next layout glides
    /// from the old one instead of fitting a new map.
    carried: bool,
    /// Counts the refreshes (a refresh reads the tree again).
    refreshes: u64,
    /// The whole view (map and board) in window coordinates.
    whole: Rect,
    board: board::Board,
    states: states::States,
    search: states::Search,
    /// The station a drag is over (a drop goes into its folder).
    drop: Option<u32>,
    /// The station under the pointer whose tooltip shows: its circle on screen and its node.
    tip: Option<(Rect, u32)>,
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

    /// Screen point of station `s` in this frame (gliding to its place).
    fn station_screen(&self, s: u32) -> V2 {
        let (d, b) = self.spot(s);
        self.at(d, b)
    }

    /// The radius of station `s` on screen.
    fn station_radius(&self, s: u32) -> f32 {
        let top = self.map.stations[s as usize].kind == filemar_core::metro::StationKind::Top;
        (if top { tm::TOP_RADIUS } else { tm::STOP_RADIUS }) * self.camera.zoom
    }

    /// The map's extent in world coordinates (names and the "YOU" halo included).
    fn bounds(&self) -> Rect {
        let m = &self.map;
        let horizontal = self.orientation() == Orientation::LeftRight;
        // Before the top: its name (left to right: beside it, else above it and the "YOU" tag); after the deepest
        // level: the names standing below their stations (left to right) or the halo of "YOU".
        let before = if horizontal { tm::TOP_RADIUS + tm::LABEL_GAP + tm::LABEL_MAX } else { tm::TOP_ROOM };
        let after = if horizontal { tm::LABEL_MAX_HORIZONTAL } else { tm::STOP_RADIUS * tm::YOU_HALO };
        let (b0, b1) = m.breadth;
        let pad = tm::STOP_RADIUS * tm::YOU_HALO;
        let (a, b) = (self.world(-before, b0 - pad), self.world(m.depth() + after, b1 + pad));
        Rect::from_two_pos(a, b)
    }

    /// Fits a new map to the view: as large as fits (between the zoom limits), its top station at the top (left to
    /// right: at the left), across centered where the map fits, else on the top station.
    fn fit(&mut self) {
        let b = self.bounds();
        let room = self.area.size() - v2(2.0 * tm::MARGIN, 2.0 * tm::MARGIN);
        let zoom = (room.x / b.width().max(1.0)).min(room.y / b.height().max(1.0)).clamp(tm::ZOOM_FIT_MIN, 1.0);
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
        self.reveal(s);
    }

    /// Scrolls station `s` (at its new place) to the middle of the view when it is not in view.
    fn reveal(&mut self, s: u32) {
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
        // A station whose folder is gone stays drawn until the next paint builds the map again: no target.
        (0..self.map.stations.len() as u32).filter(|&s| self.map.stations[s as usize].node != NONE).find(|&s| {
            let r = self.station_radius(s) + tm::HIT_SLACK;
            let d = self.station_screen(s) - p;
            d.x * d.x + d.y * d.y <= r * r
        })
    }

    /// The station whose "+n" count is under screen point `p`.
    fn count_at(&self, p: V2) -> Option<u32> {
        let slack = v2(-tm::COUNT_SLACK, -tm::COUNT_SLACK);
        let here = |s: u32| self.map.stations.get(s as usize).is_some_and(|st| st.node != NONE);
        self.counts.iter().find(|(r, s)| here(*s) && r.shrink2(slack).contains(p)).map(|&(_, s)| s)
    }

    /// The station of the keyboard focus, if on the map.
    fn cursor_station(&self) -> Option<u32> {
        self.cursor.and_then(|n| self.map.station_of(n))
    }
}

impl FileList {
    pub(super) fn is_metro(&self) -> bool {
        self.core.mode() == ViewMode::Metro
    }

    /// The view was switched to the metro map: the tab's folder becomes its top.
    pub(super) fn metro_entered(&mut self) {
        self.views.metro.anchor = None;
        self.views.metro.board.focus = false;
    }

    /// The list was refreshed: the map's tree is read again.
    pub(in crate::list) fn metro_refreshed(&mut self) {
        // A state not made yet has no scan to tell apart from a refreshed one.
        if let Some(state) = self.views.metro.made_mut() {
            state.refreshes += 1;
        }
    }

    /// The station tooltip to show: its station's circle on screen and its node.
    pub(in crate::list) fn metro_tip(&self) -> Option<(Rect, u32)> {
        if self.is_metro() { self.views.metro.tip } else { None }
    }

    /// Window position of the view's top left corner (map and board).
    pub(in crate::list) fn metro_origin(&self) -> (f32, f32) {
        (self.views.metro.whole.left(), self.views.metro.whole.top())
    }

    /// One zoom step around the middle of the view (Ctrl+Plus, Ctrl+Minus).
    pub(super) fn metro_zoom(&mut self, larger: bool, cx: &mut gpui::Context<Self>) {
        let factor = if larger { tm::ZOOM_STEP } else { 1.0 / tm::ZOOM_STEP };
        let center = self.views.metro.area.center();
        self.views.metro.zoom_at(factor, center);
        cx.notify();
    }

    /// The path of tree node `node` below the anchor.
    fn metro_path(&self, node: u32) -> Option<PathBuf> {
        let (anchor, tree) = (self.views.metro.anchor.as_ref()?, self.views.metro.tree.as_deref()?);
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
    pub(super) fn metro_node_of(tree: &Tree, anchor: &Path, path: &Path) -> Option<u32> {
        let mut node = 0;
        for part in path.strip_prefix(anchor).ok()?.iter() {
            let n = &tree.nodes[node as usize];
            let dirs = n.first + n.files..n.first + n.files + n.dirs;
            node = dirs.into_iter().find(|&c| tree.os_name(c) == part)?;
        }
        Some(node)
    }

    /// Keeps the anchor fitting the tab's folder (each paint): a folder on the map keeps it, any other becomes the
    /// new top; the tree of a folder that is not scanned follows the list. Showing or hiding hidden items and a
    /// refresh read the same anchor's tree again, which keeps the map until the new tree arrives.
    fn metro_sync_anchor(&mut self, cx: &gpui::App) {
        let local = self.search.is_none() && self.has_local_items();
        let hidden = Shared::get(cx).settings.show_hidden;
        let keep = match (&self.views.metro.anchor, &self.views.metro.tree) {
            (Some(a), _) if !local => *a == self.core.folder,
            (Some(a), None) => self.core.folder.starts_with(a),
            (Some(a), Some(tree)) => Self::metro_node_of(tree, a, &self.core.folder).is_some(),
            (None, _) => false,
        };
        let fits = self.views.metro.scan.fits_list(local, hidden, self.built_stamp(), self.views.metro.refreshes);
        if !keep {
            let mt = &mut *self.views.metro;
            mt.anchor = Some(self.core.folder.clone());
            mt.tree = None;
            mt.here = None;
            mt.unfolded.clear();
            mt.picked.clear();
            (mt.cursor, mt.hovered, mt.glide, mt.carried) = (None, None, None, false);
            self.metro_scan(local, hidden);
        } else if !fits {
            self.metro_scan(local, hidden);
        }
    }
}

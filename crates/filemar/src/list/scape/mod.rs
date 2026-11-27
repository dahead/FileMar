//! The 3D landscape view of the list (`ViewMode::Landscape`, geometry in core `scape`): the shown items stand on
//! one platform, subfolders behind it. The scene is rebuilt only when the shown items or the subfolder scan
//! change; a frame projects the visible blocks ([`paint`]). Root items are the list's own items, so selection,
//! commands, context menu and drags work as in every view; items found in the subfolders can be picked and
//! dropped on ([`picked`]); the camera follows the selection ([`input`] for the mouse and the walking keys) and
//! flies between folders ([`arrive`]) and looks down from high above (the bird's-eye view); search beams mark
//! matches ([`beams`]). Behind the overview stand the parent folder and the siblings ([`behind`]), the roads flown
//! along stay lit ([`trail`]), the watcher's changes grow, sink and glide ([`live`]), near blocks cast contact
//! shadows ([`shadow`]) and the sky follows the clock. The FSN view (`ViewMode::Fsn`) is the same machinery with
//! core `scape::fsn`'s layout, the whole tree scanned, the boxes colored by age and no hinterland; its clicks fly,
//! its wires carry rides, its arrow keys step through the tree and it prunes ([`fsn`]), light cones mark its
//! selection ([`cones`]), its overview map shows the whole tree from above ([`map`]), its search fades what does
//! not lead to a match and lights the wires to them ([`beams`]), and its objects show cut, hidden, link, no access,
//! another file system, more entries than placed, folder colors and tags by shape and material ([`looks`], with
//! the scanned subfolders' cut items, colors and tags in [`states`]).

mod arrive;
mod beams;
mod behind;
mod cones;
mod fsn;
mod ground;
mod input;
mod list_view;
mod live;
mod looks;
mod map;
mod paint;
mod picked;
mod road;
mod scan;
mod shadow;
mod states;
mod trail;
pub(in crate::list) use list_view::ScapeView;

pub(super) use scan::NodeTags;

use super::FileList;
use super::geom::{Rect, V2, v2};
use super::layout::Layout;
use crate::shared::Shared;
use crate::theme::scape as sm;
use filemar_core::scape::behind::Hinterland;
use filemar_core::scape::camera::{Camera, Flight, Travel};
use filemar_core::scape::glide::Glide;
use filemar_core::scape::project::Projector;
use filemar_core::scape::scan::{Tree, flags};
use filemar_core::scape::scene::{Owner, RootEntries, RootEntry, Scene};
use filemar_core::scape::view;
use filemar_core::settings::ViewMode;
use gpui::Context;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Scape {
    scene: Scene,
    /// What the scene was built for ([`FileList::scape_key`]).
    built: Option<SceneKey>,
    camera: Camera,
    flight: Option<Flight>,
    /// The FSN view's ride along a wire.
    travel: Option<Travel>,
    /// The folder the camera was placed for and whether that was in the FSN view, and whether the user moved it
    /// since (until then it follows the overview while items stream in).
    placed_for: PathBuf,
    placed_fsn: bool,
    moved: bool,
    /// The subfolder scan of the shown folder and a counter of its changes.
    tree: Option<Arc<Tree>>,
    tree_version: u64,
    scan: scan::ScanState,
    /// The cursor item the camera last followed.
    followed: Option<u32>,
    /// Painting buffers, kept across frames.
    visible: Vec<(u32, f32)>,
    labels: Vec<(u32, f32)>,
    /// Block under the pointer.
    hovered: Option<u32>,
    /// The chosen road and the one under the pointer.
    roads: road::RoadState,
    /// The view's area in the last paint (window coordinates).
    area: Rect,
    input: input::InputState,
    /// Time of the last walking step.
    last_step: Option<f64>,
    /// The flight waiting for the next folder's scene.
    arrival: Option<arrive::Pending>,
    /// Picked items of the subfolder scan (scan nodes).
    picked: Vec<u32>,
    /// The platform a drag hovers over.
    drop_block: Option<u32>,
    beams: beams::Beams,
    /// The parent folder and the siblings, read with the scan.
    behind: Option<Arc<Hinterland>>,
    trail: trail::Trail,
    live: live::Live,
    /// The camera is in (or flying to) the bird's-eye view.
    birds_eye: bool,
    /// The light of the hour the sky was last lit for (minute since the Unix epoch).
    daylight: Option<(i64, filemar_core::scape::sky::Daylight)>,
    /// The FSN view's pruned folders and a counter of their changes, and the glide into the layout after one.
    pruned: Vec<PathBuf>,
    prune_version: u64,
    glide: Option<Glide>,
    /// Painting buffer of the light cones, kept across frames.
    cones: Vec<(u32, f32)>,
    /// The FSN view's overview map.
    map: map::MapState,
    /// The FSN view's cut items, folder colors and tags of the scanned subfolders.
    states: states::States,
    /// The block of each shown item (by listing item) and of each scan node ([`NO_BLOCK`]: none), and the columns of
    /// the shown folder's file field, as of the scene's build (looked up every frame, so not searched for).
    item_blocks: HashMap<u32, u32>,
    node_blocks: Vec<u32>,
    root_cols: usize,
}

/// No block (in [`Scape`]'s node index).
const NO_BLOCK: u32 = u32::MAX;

/// What a scene is built from: view version, load generation, scan version, calculated folder sizes, FSN view,
/// prune version.
type SceneKey = (u64, u64, u64, usize, bool, u64);

impl Scape {
    fn projector(&self) -> Projector {
        let a = self.area;
        Projector::new(&self.camera, [a.min.x, a.min.y], [a.width(), a.height()])
    }

    /// Starts a flight of the camera to `to`.
    fn fly(&mut self, to: Camera, cx: &gpui::App) {
        let duration = crate::anim::duration(sm::FLIGHT, &Shared::get(cx).settings);
        self.flight = Some(Flight::new(self.camera, to, crate::anim::now(), duration));
        (self.travel, self.moved, self.birds_eye) = (None, true, false);
    }

    /// The user moved the camera.
    fn user_moved(&mut self) {
        (self.flight, self.travel, self.moved, self.birds_eye) = (None, None, true, false);
    }

    /// The light of the hour now (worked out once a minute).
    fn daylight(&mut self) -> filemar_core::scape::sky::Daylight {
        use filemar_core::scape::sky;
        let now = unix_now();
        match self.daylight {
            Some((minute, day)) if minute == now / 60 => day,
            _ => {
                let day = sky::daylight(sky::local_hour(now));
                self.daylight = Some((now / 60, day));
                day
            }
        }
    }

    /// Whether block `b` is well inside the view and not far away.
    fn shows(&self, b: u32) -> bool {
        let block = &self.scene.blocks[b as usize];
        let center = block.aabb.center();
        if center.distance(self.camera.pos) > 60.0 {
            return false;
        }
        let a = self.area;
        let inner = Rect::from_center_size(a.center(), v2(a.width() * 0.8, a.height() * 0.8));
        self.projector().point(center).is_some_and(|p| inner.contains(v2(p[0], p[1])))
    }

    /// Indexes a new scene's blocks by item (`view`: the shown items it was built from) and by scan node, and
    /// counts the columns of the shown folder's file field (the arrow keys move through it).
    fn index_blocks(&mut self, view: &[u32]) {
        self.item_blocks.clear();
        self.node_blocks.clear();
        let mut files = 0usize;
        for (b, block) in self.scene.blocks.iter().enumerate() {
            match block.owner {
                Owner::Row(row) => {
                    files += usize::from(!block.is_platform());
                    if let Some(&item) = view.get(row as usize) {
                        self.item_blocks.entry(item).or_insert(b as u32);
                    }
                }
                Owner::Node(n) => {
                    let n = n as usize;
                    if self.node_blocks.len() <= n {
                        self.node_blocks.resize(n + 1, NO_BLOCK);
                    }
                    if self.node_blocks[n] == NO_BLOCK {
                        self.node_blocks[n] = b as u32;
                    }
                }
                Owner::Root | Owner::Behind(_) => {}
            }
        }
        self.root_cols = (files as f32).sqrt().ceil().max(1.0) as usize;
    }

    /// The block of scan node `node`.
    fn block_of_node(&self, node: u32) -> Option<u32> {
        self.node_blocks.get(node as usize).copied().filter(|&b| b != NO_BLOCK)
    }
}

/// The shown items as the scene reads them: names only of the items it places.
struct Shown<'a> {
    list: &'a FileList,
}

impl RootEntries for Shown<'_> {
    fn count(&self) -> usize {
        self.list.core.view.len()
    }

    fn is_folder(&self, row: usize) -> bool {
        self.list.core.listing.item(self.list.core.view[row] as usize).is_dir()
    }

    fn entry(&self, row: usize) -> RootEntry<'_> {
        let i = self.list.core.view[row];
        let it = self.list.core.listing.item(i as usize);
        // A folder's size is its total only once it was calculated.
        let size = if !it.is_dir() || self.list.folder_size_known(i) { it.size } else { 0 };
        let hidden = if it.is_hidden() { flags::HIDDEN } else { 0 };
        let flags = hidden | if it.is_link() { flags::LINK } else { 0 };
        let name = self.list.core.listing.name(i as usize);
        RootEntry { name, size, modified: it.modified, folder: it.is_dir(), flags }
    }
}

/// Now, seconds since the Unix epoch.
fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

impl FileList {
    /// Brings the scene and the camera up to date before a frame: rebuilds the scene when the shown items or the
    /// scan changed, places the camera for a new folder, and flies to the cursor item when it moved out of sight.
    fn scape_sync(&mut self, cx: &mut Context<Self>) {
        let new_folder =
            self.views.scape.placed_for != self.core.folder || self.views.scape.placed_fsn != self.is_fsn();
        if new_folder {
            self.views.scape.placed_for = self.core.folder.clone();
            self.views.scape.placed_fsn = self.is_fsn();
            self.views.scape.roads = road::RoadState::default();
            self.scape_forget_scan();
        }
        if self.has_selection() {
            self.views.scape.picked.clear();
        }
        self.scape_scan();
        let key = self.scape_key();
        let rebuilt = self.views.scape.built != Some(key);
        if rebuilt {
            // Only a prune changed: the tree glides into its new layout.
            let pruning = self
                .views
                .scape
                .built
                .is_some_and(|k| k.5 != key.5 && (k.0, k.1, k.2, k.3, k.4) == (key.0, key.1, key.2, key.3, key.4));
            self.views.scape.built = Some(key);
            self.views.scape.glide = None;
            let now = unix_now();
            let scene = if self.is_fsn() {
                self.fsn_build(now)
            } else {
                let mut scene = Scene::build(&Shown { list: self }, self.views.scape.tree.as_deref(), now);
                if let Some(h) = self.views.scape.behind.as_deref() {
                    scene.add_hinterland(h, now);
                }
                scene
            };
            let old = std::mem::replace(&mut self.views.scape.scene, scene);
            self.views.scape.index_blocks(&self.core.view);
            if pruning {
                self.fsn_glide_from(&old, cx);
            }
            (self.views.scape.hovered, self.views.scape.drop_block) = (None, None);
            self.scape_roads_rebuilt();
            self.scape_trail_rebuilt();
            self.scape_live_rebuilt();
            if !self.views.scape.moved {
                // Unmoved, the camera keeps to the overview while items stream in (a flight heads for it).
                let to = self.scape_overview_pose();
                match self.views.scape.flight {
                    Some(f) => self.views.scape.flight = Some(f.retarget(to, crate::anim::now())),
                    None => self.views.scape.camera = to,
                }
            }
        }
        if new_folder {
            self.views.scape.camera = self.scape_overview_pose();
            (self.views.scape.flight, self.views.scape.travel, self.views.scape.moved, self.views.scape.birds_eye) =
                (None, None, false, false);
            self.views.scape.followed = self.core.sel.cursor;
        }
        if rebuilt || new_folder {
            self.scape_arrive(cx);
        }
        self.scape_update_beams(cx);
        if self.is_fsn() {
            self.scape_sync_states(cx);
        }
        if self.core.sel.cursor != self.views.scape.followed {
            self.views.scape.followed = self.core.sel.cursor;
            if let Some(b) = self.core.sel.cursor.and_then(|item| self.scape_block_of_item(item))
                && !self.views.scape.shows(b)
            {
                let to = if self.is_fsn() {
                    view::fsn_focus(&self.views.scape.scene, b, &self.views.scape.camera)
                } else {
                    view::focus(&self.views.scape.scene, b)
                };
                self.views.scape.fly(to, cx);
            }
        }
        self.core.layout = Layout::Grid { cell: v2(1.0, 1.0), cols: self.views.scape.root_cols.max(1) };
        self.core.scroll.to_item = None;
    }

    /// Moves the camera along flights and walking; returns whether it keeps moving (another frame is needed).
    fn scape_tick(&mut self, shift: bool) -> bool {
        let now = crate::anim::now();
        let s = &mut *self.views.scape;
        if let Some(f) = s.flight {
            let (camera, done) = f.at(now);
            s.camera = camera;
            if done {
                s.flight = None;
            }
        }
        if let Some(t) = &s.travel {
            let (camera, done) = t.at(now);
            s.camera = camera;
            if done {
                s.travel = None;
            }
        }
        if let Some(g) = &s.glide
            && !g.apply(&mut s.scene, now)
        {
            s.glide = None;
        }
        let dir = s.input.walk_direction(&s.camera);
        let walking = dir != filemar_core::scape::math::Vec3::ZERO;
        if walking {
            let dt = s.last_step.map_or(0.0, |t| (now - t) as f32).min(0.1);
            let speed = sm::WALK_SPEED * if shift { sm::SPRINT_FACTOR } else { 1.0 };
            s.user_moved();
            s.camera.translate(dir * (speed * dt));
            s.last_step = Some(now);
        } else {
            s.last_step = None;
        }
        s.flight.is_some() || s.travel.is_some() || s.glide.is_some() || walking
    }

    /// The block of the shown item `item`.
    fn scape_block_of_item(&self, item: u32) -> Option<u32> {
        self.views.scape.item_blocks.get(&item).copied()
    }

    /// The row of the shown item whose block is under the window point `p` (drop targets, middle click).
    pub(super) fn scape_row_at(&self, p: V2) -> Option<usize> {
        // A scene older than the view would name another item.
        if !self.views.scape.area.contains(p) || self.views.scape.built != Some(self.scape_key()) {
            return None;
        }
        let b = self.scape_pick(p)?;
        match self.views.scape.scene.blocks[b as usize].owner {
            Owner::Row(row) => Some(row as usize).filter(|&r| r < self.core.view.len()),
            _ => None,
        }
    }

    /// What the scene is built from.
    fn scape_key(&self) -> SceneKey {
        let s = &*self.views.scape;
        (
            self.core.view_version,
            self.core.load_generation,
            s.tree_version,
            self.sized_count(),
            self.is_fsn(),
            s.prune_version,
        )
    }

    /// The overview of the shown folder: the landscape's, or the FSN view's fitted to the view's width.
    fn scape_overview_pose(&self) -> Camera {
        if !self.is_fsn() {
            return view::overview(&self.views.scape.scene);
        }
        let a = self.views.scape.area;
        let aspect = if a.height() > 0.0 { a.width() / a.height() } else { 1.6 };
        view::fsn_overview(&self.views.scape.scene, aspect)
    }

    fn scape_pick(&self, p: V2) -> Option<u32> {
        // The overview map covers what lies behind it.
        if self.scape_in_map(p) {
            return None;
        }
        let ray = self.views.scape.projector().ray([p.x, p.y]);
        self.views.scape.scene.pick(self.views.scape.camera.pos, ray)
    }

    /// The name shown for `owner`.
    fn scape_name(&self, owner: Owner) -> &str {
        match owner {
            Owner::Root => self
                .core
                .folder
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_else(|| self.core.folder.to_str().unwrap_or("")),
            Owner::Row(row) => self.display_name(self.core.view[row as usize] as usize),
            Owner::Node(n) => self.views.scape.tree.as_ref().map_or("", |t| t.name(n)),
            Owner::Behind(i) => self.scape_behind_name(i),
        }
    }

    /// Where the rename field goes in the landscape: over the label of the renamed item.
    pub(super) fn scape_rename_rect(&self, item: u32, height: f32) -> Option<Rect> {
        let b = self.scape_block_of_item(item)?;
        let anchor = self.views.scape.scene.blocks[b as usize].label_anchor();
        let p = self.views.scape.projector().point(anchor)?;
        let r = Rect::from_center_size(v2(p[0], p[1] - height / 2.0), v2(sm::RENAME_WIDTH, height));
        self.views.scape.area.contains(r.center()).then_some(r)
    }

    /// Zoom in the landscape: the camera moves forward (`true`) or back one step.
    pub(super) fn scape_zoom(&mut self, forward: bool, cx: &mut Context<Self>) {
        self.scape_dolly(if forward { 1.0 } else { -1.0 }, cx);
    }

    fn scape_dolly(&mut self, notches: f32, cx: &mut Context<Self>) {
        let s = &mut *self.views.scape;
        s.user_moved();
        s.camera.translate(s.camera.forward() * (notches * sm::WHEEL_STEP));
        cx.notify();
    }

    /// Flies back to the overview of the shown folder (Home).
    pub(super) fn scape_overview(&mut self, cx: &mut Context<Self>) {
        let to = self.scape_overview_pose();
        self.views.scape.fly(to, cx);
        cx.notify();
    }

    /// Flies to the bird's-eye view, high above the shown folder looking straight down, or back to the overview
    /// when the camera is already there.
    pub fn toggle_birds_eye(&mut self, cx: &mut Context<Self>) {
        if !self.is_landscape() {
            return;
        }
        if self.views.scape.birds_eye {
            return self.scape_overview(cx);
        }
        let to = view::birds_eye(&self.views.scape.scene);
        self.views.scape.fly(to, cx);
        self.views.scape.birds_eye = true;
        cx.notify();
    }

    /// Whether the landscape's camera is in (or flying to) the bird's-eye view.
    pub fn in_birds_eye(&self) -> bool {
        self.is_landscape() && self.views.scape.birds_eye
    }

    /// Whether a 3D view shows the list: the landscape or the FSN view, which share this machinery.
    pub(super) fn is_landscape(&self) -> bool {
        matches!(self.core.mode(), ViewMode::Landscape | ViewMode::Fsn)
    }

    pub(super) fn is_fsn(&self) -> bool {
        self.core.mode() == ViewMode::Fsn
    }
}

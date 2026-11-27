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

pub(super) use scan::NodeTags;

use super::FileList;
use super::built::Built;
use super::content::{IndexStamp, ItemRef};
use super::core::ListCore;
use super::geom::{Rect, V2, v2};
use super::layout::Layout;
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::shared::Shared;
use crate::theme::scape as sm;
use filemar_core::listing::ItemIx;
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
    followed: Option<ItemRef>,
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
    /// The block of each shown item (by listing item, for the scene it was found in) and of each scan node
    /// ([`NO_BLOCK`]: none), and the columns of the shown folder's file field, as of the scene's build (looked up
    /// every frame, so not searched for).
    item_blocks: Built<SceneKey, HashMap<ItemIx, u32>>,
    node_blocks: Vec<u32>,
    root_cols: usize,
}

/// No block (in [`Scape`]'s node index).
const NO_BLOCK: u32 = u32::MAX;

/// What a scene is built from: view version, what an item index means, scan version, calculated folder sizes, FSN
/// view, prune version.
type SceneKey = (u64, IndexStamp, u64, usize, bool, u64);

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
    fn index_blocks(&mut self, key: SceneKey, view: &[ItemIx]) {
        let mut item_blocks = self.item_blocks.rebuild(key);
        if let Some(blocks) = item_blocks.as_mut() {
            blocks.clear();
        }
        self.node_blocks.clear();
        let mut files = 0usize;
        for (b, block) in self.scene.blocks.iter().enumerate() {
            match block.owner {
                Owner::Row(row) => {
                    files += usize::from(!block.is_platform());
                    if let (Some(&item), Some(blocks)) = (view.get(row as usize), item_blocks.as_mut()) {
                        blocks.entry(item).or_insert(b as u32);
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
struct Shown<'a, 'b> {
    list: &'a ViewRead<'b>,
}

impl RootEntries for Shown<'_, '_> {
    fn count(&self) -> usize {
        self.list.core.view().len()
    }

    fn is_folder(&self, row: usize) -> bool {
        self.list.core.listing.item(self.list.core.view()[row]).is_dir()
    }

    fn entry(&self, row: usize) -> RootEntry<'_> {
        let i = self.list.core.view()[row];
        let it = self.list.core.listing.item(i);
        // A folder's size is its total only once it was calculated.
        let size = if !it.is_dir() || self.list.folder_size_known(i) { it.size } else { 0 };
        let hidden = if it.is_hidden() { flags::HIDDEN } else { 0 };
        let flags = hidden | if it.is_link() { flags::LINK } else { 0 };
        let name = self.list.core.listing.name(i);
        RootEntry { name, size, modified: it.modified, folder: it.is_dir(), flags }
    }
}

/// Now, seconds since the Unix epoch.
fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

impl Scape {
    /// The camera counts the cursor item as followed (it flies there, or the user put it there).
    fn follows_cursor(&mut self, core: &ListCore) {
        self.followed = core.sel.cursor.map(|c| core.item_ref(c));
    }

    /// Brings the scene and the camera up to date before a frame: rebuilds the scene when the shown items or the
    /// scan changed, places the camera for a new folder, and flies to the cursor item when it moved out of sight.
    fn sync(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        let new_folder = self.placed_for != vcx.core.folder() || self.placed_fsn != (vcx.core.mode() == ViewMode::Fsn);
        if new_folder {
            self.placed_for = vcx.core.folder().to_path_buf();
            self.placed_fsn = vcx.core.mode() == ViewMode::Fsn;
            self.roads = road::RoadState::default();
            self.forget_scan();
        }
        if vcx.core.has_selection() {
            self.picked.clear();
        }
        self.scan(vcx);
        let key = self.scene_key(&vcx.read());
        let rebuilt = self.built != Some(key);
        if rebuilt {
            // Only a prune changed: the tree glides into its new layout.
            let pruning = self
                .built
                .is_some_and(|k| k.5 != key.5 && (k.0, k.1, k.2, k.3, k.4) == (key.0, key.1, key.2, key.3, key.4));
            self.built = Some(key);
            self.glide = None;
            let now = unix_now();
            let scene = if vcx.core.mode() == ViewMode::Fsn {
                self.build(&vcx.read(), now)
            } else {
                let mut scene = Scene::build(&Shown { list: &vcx.read() }, self.tree.as_deref(), now);
                if let Some(h) = self.behind.as_deref() {
                    scene.add_hinterland(h, now);
                }
                scene
            };
            let old = std::mem::replace(&mut self.scene, scene);
            self.index_blocks(key, vcx.core.view());
            if pruning {
                self.glide_from(&old, cx);
            }
            (self.hovered, self.drop_block) = (None, None);
            self.roads_rebuilt(vcx);
            self.trail_rebuilt(vcx);
            self.live_rebuilt(&vcx.read());
            if !self.moved {
                // Unmoved, the camera keeps to the overview while items stream in (a flight heads for it).
                let to = self.overview_pose(&vcx.read());
                match self.flight {
                    Some(f) => self.flight = Some(f.retarget(to, crate::anim::now())),
                    None => self.camera = to,
                }
            }
        }
        if new_folder {
            self.camera = self.overview_pose(&vcx.read());
            (self.flight, self.travel, self.moved, self.birds_eye) = (None, None, false, false);
            self.follows_cursor(vcx.core);
        }
        if rebuilt || new_folder {
            self.arrive(vcx, cx);
        }
        self.update_beams(vcx, cx);
        if vcx.core.mode() == ViewMode::Fsn {
            self.sync_states(vcx, cx);
        }
        let moved = match self.followed.map(|r| vcx.core.resolve(r)) {
            // Renumbered by a refresh (the cursor is the same file again) or removed: not a move of the cursor.
            Some(None) => {
                self.follows_cursor(vcx.core);
                false
            }
            followed => followed.flatten() != vcx.core.sel.cursor,
        };
        if moved {
            self.follows_cursor(vcx.core);
            if let Some(b) = vcx.core.sel.cursor.and_then(|item| self.block_of_item(&vcx.read(), item))
                && !self.shows(b)
            {
                let to = if vcx.core.mode() == ViewMode::Fsn {
                    view::fsn_focus(&self.scene, b, &self.camera)
                } else {
                    view::focus(&self.scene, b)
                };
                self.fly(to, cx);
            }
        }
        vcx.core.layout = Layout::Grid { cell: v2(1.0, 1.0), cols: self.root_cols.max(1) };
        vcx.core.scroll.to_item = None;
    }

    /// Moves the camera along flights and walking; returns whether it keeps moving (another frame is needed).
    fn tick(&mut self, shift: bool) -> bool {
        let now = crate::anim::now();
        if let Some(f) = self.flight {
            let (camera, done) = f.at(now);
            self.camera = camera;
            if done {
                self.flight = None;
            }
        }
        if let Some(t) = &self.travel {
            let (camera, done) = t.at(now);
            self.camera = camera;
            if done {
                self.travel = None;
            }
        }
        if let Some(g) = &self.glide
            && !g.apply(&mut self.scene, now)
        {
            self.glide = None;
        }
        let dir = self.input.walk_direction(&self.camera);
        let walking = dir != filemar_core::scape::math::Vec3::ZERO;
        if walking {
            let dt = self.last_step.map_or(0.0, |t| (now - t) as f32).min(0.1);
            let speed = sm::WALK_SPEED * if shift { sm::SPRINT_FACTOR } else { 1.0 };
            self.user_moved();
            self.camera.translate(dir * (speed * dt));
            self.last_step = Some(now);
        } else {
            self.last_step = None;
        }
        self.flight.is_some() || self.travel.is_some() || self.glide.is_some() || walking
    }

    /// The block of the shown item `item`, while the scene is the one of the list as it is now.
    fn block_of_item(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<u32> {
        self.item_blocks.get(self.scene_key(vcx))?.get(&item).copied()
    }

    /// The row of the shown item whose block is under the window point `p` (drop targets, middle click).
    pub(super) fn row_under(&self, vcx: &ViewRead<'_>, p: V2) -> Option<usize> {
        // A scene older than the view would name another item.
        if !self.area.contains(p) || self.built != Some(self.scene_key(vcx)) {
            return None;
        }
        let b = self.pick(p)?;
        match self.scene.blocks[b as usize].owner {
            Owner::Row(row) => Some(row as usize).filter(|&r| r < vcx.core.view().len()),
            _ => None,
        }
    }

    /// What the scene is built from.
    fn scene_key(&self, vcx: &ViewRead<'_>) -> SceneKey {
        (
            vcx.core.view_version,
            vcx.core.index_stamp(),
            self.tree_version,
            vcx.sized_count(),
            vcx.core.mode() == ViewMode::Fsn,
            self.prune_version,
        )
    }

    /// The overview of the shown folder: the landscape's, or the FSN view's fitted to the view's width.
    fn overview_pose(&self, vcx: &ViewRead<'_>) -> Camera {
        if vcx.core.mode() != ViewMode::Fsn {
            return view::overview(&self.scene);
        }
        let a = self.area;
        let aspect = if a.height() > 0.0 { a.width() / a.height() } else { 1.6 };
        view::fsn_overview(&self.scene, aspect)
    }

    fn pick(&self, p: V2) -> Option<u32> {
        // The overview map covers what lies behind it.
        if self.in_map(p) {
            return None;
        }
        let ray = self.projector().ray([p.x, p.y]);
        self.scene.pick(self.camera.pos, ray)
    }

    /// The name shown for `owner`.
    fn name<'a>(&'a self, vcx: &'a ViewRead<'_>, owner: Owner) -> &'a str {
        match owner {
            Owner::Root => vcx
                .core
                .folder()
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_else(|| vcx.core.folder().to_str().unwrap_or("")),
            Owner::Row(row) => vcx.display_name(vcx.core.view()[row as usize]),
            Owner::Node(n) => self.tree.as_ref().map_or("", |t| t.name(n)),
            Owner::Behind(i) => self.behind_name(i),
        }
    }

    /// Where the rename field goes in the landscape: over the label of the renamed item.
    pub(super) fn rename_rect(&self, vcx: &ViewRead<'_>, item: ItemIx, height: f32) -> Option<Rect> {
        let b = self.block_of_item(vcx, item)?;
        let anchor = self.scene.blocks[b as usize].label_anchor();
        let p = self.projector().point(anchor)?;
        let r = Rect::from_center_size(v2(p[0], p[1] - height / 2.0), v2(sm::RENAME_WIDTH, height));
        self.area.contains(r.center()).then_some(r)
    }

    /// Zoom in the landscape: the camera moves forward (`true`) or back one step.
    pub(super) fn zoom_step(&mut self, forward: bool, cx: &mut Context<FileList>) {
        self.dolly(if forward { 1.0 } else { -1.0 }, cx);
    }

    pub(super) fn dolly(&mut self, notches: f32, cx: &mut Context<FileList>) {
        self.user_moved();
        self.camera.translate(self.camera.forward() * (notches * sm::WHEEL_STEP));
        cx.notify();
    }

    /// Flies back to the overview of the shown folder (Home).
    pub(super) fn overview(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        let to = self.overview_pose(&vcx.read());
        self.fly(to, cx);
        cx.notify();
    }

    /// Flies to the bird's-eye view, high above the shown folder looking straight down, or back to the overview
    /// when the camera is already there.
    pub(in crate::list) fn toggle_birds_eye(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        if !self.is_landscape(&vcx.read()) {
            return;
        }
        if self.birds_eye {
            return self.overview(vcx, cx);
        }
        let to = view::birds_eye(&self.scene);
        self.fly(to, cx);
        self.birds_eye = true;
        cx.notify();
    }

    /// Whether the landscape's camera is in (or flying to) the bird's-eye view.
    pub(in crate::list) fn in_birds_eye(&self, vcx: &ViewRead<'_>) -> bool {
        self.is_landscape(vcx) && self.birds_eye
    }

    /// Whether a 3D view shows the list: the landscape or the FSN view, which share this machinery.
    pub(super) fn is_landscape(&self, vcx: &ViewRead<'_>) -> bool {
        matches!(vcx.core.mode(), ViewMode::Landscape | ViewMode::Fsn)
    }
}

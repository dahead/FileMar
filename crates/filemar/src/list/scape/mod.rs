//! The 3D landscape view of the list (`ViewMode::Landscape`, geometry in core `scape`): the shown items stand on one
//! platform, subfolders behind it. The scene is rebuilt only when the shown items or the subfolder scan change
//! ([`scene`]); a frame projects the visible blocks ([`paint`]). Root items are the list's own items, so selection,
//! commands, context menu and drags work as in every view; items found in the subfolders can be picked and dropped on
//! ([`picked`]); the camera follows the selection ([`camera`], [`input`] for the mouse and the walking keys) and flies
//! between folders ([`arrive`]) and looks down from high above (the bird's-eye view); search beams mark matches
//! ([`beams`]). Behind the overview stand the parent folder and the siblings ([`behind`]), the roads flown along stay
//! lit ([`trail`]), the watcher's changes grow, sink and glide ([`live`]), near blocks cast contact shadows
//! ([`shadow`]) and the sky follows the clock. The FSN view (`ViewMode::Fsn`) is the same machinery with core
//! `scape::fsn`'s layout, the whole tree scanned, the boxes colored by age and no hinterland; its clicks fly, its wires
//! carry rides, its arrow keys step through the tree and it prunes ([`fsn`]), light cones mark its selection
//! ([`cones`]), its overview map shows the whole tree from above ([`map`]), its search fades what does not lead to a
//! match and lights the wires to them ([`beams`]), and its objects show cut, hidden, link, no access, another file
//! system, more entries than placed, folder colors and tags by shape and material ([`looks`], with the scanned
//! subfolders' cut items, colors and tags in [`states`]).

mod arrive;
mod beams;
mod behind;
mod camera;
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
mod scene;
mod shadow;
mod states;
mod trail;

pub(super) use scan::NodeTags;
use scene::Shown;

use super::built::Built;
use super::core::{IndexStamp, NamedRef};
use super::geom::{Rect, V2, v2};
use crate::list::view_cx::ViewRead;
use crate::list::view_parts::{DropState, Hover};
use crate::theme::scape as sm;
use filemar_core::settings::ViewMode;
use filemar_fs::listing::ItemIx;
use filemar_scenes::scape::Glide;
use filemar_scenes::scape::Hinterland;
use filemar_scenes::scape::Projector;
use filemar_scenes::scape::Tree;
use filemar_scenes::scape::{Camera, Flight, Travel};
use filemar_scenes::scape::{Owner, Scene};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// The scene and what it was built for ([`Scape::scene_key`]): the block of each shown item (by listing item, for
/// the scene it was found in) and of each scan node ([`NO_BLOCK`]: none), and the columns of the shown folder's file
/// field, as of the scene's build (looked up every frame, so not searched for).
#[derive(Default)]
struct Stage {
    scene: Scene,
    built: Option<SceneKey>,
    item_blocks: Built<SceneKey, HashMap<ItemIx, u32>>,
    node_blocks: Vec<u32>,
    root_cols: usize,
}

/// The camera and how it moves: a flight, the FSN view's ride along a wire, the glide into the layout after a prune,
/// the flight waiting for the next folder's scene, whether the camera is in (or flying to) the bird's-eye view, the
/// time of the last walking step and the walking keys held.
#[derive(Default)]
struct Rig {
    camera: Camera,
    flight: Option<Flight>,
    travel: Option<Travel>,
    glide: Option<Glide>,
    arrival: Option<arrive::Pending>,
    birds_eye: bool,
    last_step: Option<f64>,
    keys: input::KeysHeld,
}

/// The folder the camera was placed for and whether that was in the FSN view, whether the user moved it since (until
/// then it follows the overview while items stream in), and the cursor item it last followed.
#[derive(Default)]
struct Placed {
    folder: PathBuf,
    fsn: bool,
    moved: bool,
    followed: Option<NamedRef>,
}

/// The subfolder scan of the shown folder, a counter of its changes (and of the hinterland's), the running scan,
/// and the parent folder and the siblings, read with the scan.
#[derive(Default)]
struct Survey {
    tree: Option<Arc<Tree>>,
    tree_version: u64,
    scan: scan::ScanState,
    behind: Option<Arc<Hinterland>>,
}

/// What a frame is drawn with: the view's area in the last paint (window coordinates), the painting buffers of the
/// blocks, labels and light cones (kept across frames), and the light of the hour the sky was last lit for (minute
/// since the Unix epoch).
#[derive(Default)]
struct ScapeCanvas {
    area: Rect,
    visible: Vec<(u32, f32)>,
    labels: Vec<(u32, f32)>,
    cones: Vec<(u32, f32)>,
    daylight: Option<(i64, filemar_scenes::scape::Daylight)>,
}

/// What lies on the scene: the chosen road and the one under the pointer, the search beams, the roads flown along,
/// the watcher's changes.
#[derive(Default)]
struct Effects {
    roads: road::RoadState,
    beams: beams::Beams,
    trail: trail::Trail,
    live: live::Live,
}

/// The FSN view's own state: the pruned folders and a counter of their changes, the overview map, and the cut items,
/// folder colors and tags of the scanned subfolders.
#[derive(Default)]
struct FsnState {
    pruned: Vec<PathBuf>,
    prune_version: u64,
    map: map::MapState,
    states: states::States,
}

#[derive(Default)]
pub(super) struct Scape {
    stage: Stage,
    rig: Rig,
    placed: Placed,
    survey: Survey,
    /// The block under the pointer.
    hover: Hover<u32>,
    /// The platform a drag hovers over and the button held down.
    drops: DropState<u32, input::Press>,
    /// Picked items of the subfolder scan (scan nodes).
    picked: Vec<u32>,
    paint: ScapeCanvas,
    fx: Effects,
    fsn: FsnState,
}

/// No block (in [`Scape`]'s node index).
const NO_BLOCK: u32 = u32::MAX;

/// What a scene is built from: view version, what an item index means, scan version, calculated folder sizes, FSN
/// view, prune version.
type SceneKey = (u64, IndexStamp, u64, usize, bool, u64);

impl Scape {
    fn projector(&self) -> Projector {
        let a = self.paint.area;
        Projector::new(&self.rig.camera, [a.min.x, a.min.y], [a.width(), a.height()])
    }

    /// The light of the hour now (worked out once a minute).
    fn daylight(&mut self) -> filemar_scenes::scape::Daylight {
        use filemar_scenes::scape;
        let now = unix_now();
        match self.paint.daylight {
            Some((minute, day)) if minute == now / 60 => day,
            _ => {
                let day = scape::daylight(scape::local_hour(now));
                self.paint.daylight = Some((now / 60, day));
                day
            }
        }
    }

    /// The block of scan node `node`.
    fn block_of_node(&self, node: u32) -> Option<u32> {
        self.stage.node_blocks.get(node as usize).copied().filter(|&b| b != NO_BLOCK)
    }
}

/// Now, seconds since the Unix epoch.
fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

impl Scape {
    /// The block of the shown item `item`, while the scene is the one of the list as it is now.
    fn block_of_item(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<u32> {
        self.stage.item_blocks.get(self.scene_key(vcx))?.get(&item).copied()
    }

    /// The row of the shown item whose block is under the window point `p` (drop targets, middle click).
    pub(super) fn row_under(&self, vcx: &ViewRead<'_>, p: V2) -> Option<usize> {
        // A scene older than the view would name another item.
        if !self.paint.area.contains(p) || self.stage.built != Some(self.scene_key(vcx)) {
            return None;
        }
        let b = self.pick(p)?;
        match self.stage.scene.blocks()[b as usize].owner {
            Owner::Row(row) => Some(row as usize).filter(|&r| r < vcx.core.shown().view().len()),
            _ => None,
        }
    }

    fn pick(&self, p: V2) -> Option<u32> {
        // The overview map covers what lies behind it.
        if self.in_map(p) {
            return None;
        }
        let ray = self.projector().ray([p.x, p.y]);
        self.stage.scene.pick(self.rig.camera.pos, ray)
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
            Owner::Row(row) => vcx.display_name(vcx.core.shown().view()[row as usize]),
            Owner::Node(n) => self.survey.tree.as_ref().map_or("", |t| t.name(n)),
            Owner::Behind(i) => self.behind_name(i),
        }
    }

    /// Where the rename field goes in the landscape: over the label of the renamed item.
    pub(super) fn rename_rect(&self, vcx: &ViewRead<'_>, item: ItemIx, height: f32) -> Option<Rect> {
        let b = self.block_of_item(vcx, item)?;
        let anchor = self.stage.scene.blocks()[b as usize].label_anchor();
        let p = self.projector().point(anchor)?;
        let r = Rect::from_center_size(v2(p[0], p[1] - height / 2.0), v2(sm::RENAME_WIDTH, height));
        self.paint.area.contains(r.center()).then_some(r)
    }

    /// Whether a 3D view shows the list: the landscape or the FSN view, which share this machinery.
    pub(super) fn is_landscape(&self, vcx: &ViewRead<'_>) -> bool {
        matches!(vcx.core.mode(), ViewMode::Landscape | ViewMode::Fsn)
    }
}

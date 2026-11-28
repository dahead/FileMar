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
use super::content::{IndexStamp, NamedRef};
use super::geom::{Rect, V2, v2};
use crate::list::view_cx::ViewRead;
use crate::theme::scape as sm;
use filemar_core::listing::ItemIx;
use filemar_core::scape::behind::Hinterland;
use filemar_core::scape::camera::{Camera, Flight, Travel};
use filemar_core::scape::glide::Glide;
use filemar_core::scape::project::Projector;
use filemar_core::scape::scan::Tree;
use filemar_core::scape::scene::{Owner, Scene};
use filemar_core::settings::ViewMode;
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
    followed: Option<NamedRef>,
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

    /// The block of scan node `node`.
    fn block_of_node(&self, node: u32) -> Option<u32> {
        self.node_blocks.get(node as usize).copied().filter(|&b| b != NO_BLOCK)
    }
}

/// Now, seconds since the Unix epoch.
fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

impl Scape {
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
        match self.scene.blocks()[b as usize].owner {
            Owner::Row(row) => Some(row as usize).filter(|&r| r < vcx.core.view().len()),
            _ => None,
        }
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
        let anchor = self.scene.blocks()[b as usize].label_anchor();
        let p = self.projector().point(anchor)?;
        let r = Rect::from_center_size(v2(p[0], p[1] - height / 2.0), v2(sm::RENAME_WIDTH, height));
        self.area.contains(r.center()).then_some(r)
    }

    /// Whether a 3D view shows the list: the landscape or the FSN view, which share this machinery.
    pub(super) fn is_landscape(&self, vcx: &ViewRead<'_>) -> bool {
        matches!(vcx.core.mode(), ViewMode::Landscape | ViewMode::Fsn)
    }
}

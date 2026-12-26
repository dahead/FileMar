//! The 3D landscape view of the list (`LANDSCAPE`, geometry in the UI-free [`model`]): the shown items stand on one
//! platform, subfolders behind it. The scene is rebuilt only when the shown items or the subfolder scan change
//! ([`scene`]); a frame projects the visible blocks ([`paint`], drawn through a [`paint::Frame`] that reads the parts).
//! Root items are the list's own items, so selection, commands, context menu and drags work as in every view; items
//! found in the subfolders can be picked and dropped on ([`picked`]); the camera follows the selection ([`camera`],
//! [`input`] for the mouse and the walking keys) and flies between folders ([`arrive`]) and looks down from high above
//! (the bird's-eye view); search beams mark matches ([`beams`]). Behind the overview stand the parent folder and the
//! siblings ([`behind`]), the roads flown along stay lit ([`trail`]), the watcher's changes grow, sink and glide
//! ([`live`]), near blocks cast contact shadows ([`shadow`]) and the sky follows the clock. The FSN view (`FSN`) is the
//! same machinery with `model::fsn`'s layout, the whole tree scanned, the boxes colored by age and no hinterland; its
//! clicks fly, its wires carry rides, its arrow keys step through the tree and it prunes ([`fsn`]), light cones mark
//! its selection ([`cones`]), its overview map shows the whole tree from above ([`map`]), its search fades what does
//! not lead to a match and lights the wires to them ([`beams`]), and its objects show cut, hidden, link, no access,
//! another file system, more entries than placed, folder colors and tags by shape and material ([`looks`], with the
//! scanned subfolders' cut items, colors and tags in [`states`]).
//!
//! [`Scape`] only composes its parts and routes between them: the scene and its indexes ([`Stage`]), the camera's
//! motion ([`Rig`]), the scan ([`Survey`]), the picks, the effects on the scene and the FSN view's own state; what
//! reads the scene and the scan together goes through a [`Sight`] ([`sight`]). Which of the two views shows the list
//! is a [`ScapeMode`] ([`mode`]); projected points become GPUI's in [`screen`].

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
mod mode;
mod model;
mod paint;
mod picked;
mod prefs;
mod road;
mod scan;
mod scene;
mod screen;
mod shadow;
mod sight;
mod states;
mod theme;
mod trail;

use filemar_core::settings::ViewId;
use filemar_ui_base::pen::Pen;
pub(crate) use filemar_view::node_tags::NodeTags;
use filemar_view::registry::{FolderChange, ModeIcon, ModeSpec, ViewSpec, empty_of, make_of};
pub(crate) use mode::ScapeMode;
use scene::Shown;
use sight::Sight;

use crate::model::Glide;
use crate::model::Hinterland;
use crate::model::Projector;
use crate::model::Scene;
use crate::model::{BlockId, MemberIx, Seen};
use crate::model::{Camera, Flight, Travel};
use filemar_core::settings::ModeId;
use filemar_fs::listing::ItemIx;
use filemar_fs::time::Timestamp;
use filemar_fs::tree::Tree;
use filemar_ui_base::geom::{Rect, V2};
use filemar_view::built::Built;
use filemar_view::core::{IndexStamp, NamedRef};
use filemar_view::view_cx::ViewRead;
use filemar_view::view_parts::{DropState, Hover};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// The view's id, the address of its worker messages.
pub(crate) const ID: ViewId = ViewId::new("scape");
/// Its preferences: its section of the settings.
const PREFS: filemar_core::view_sections::Section<ScapePrefs> = filemar_core::view_sections::Section::new(ID);

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct ScapePrefs {
    /// The FSN view shows its overview map.
    map: bool,
}

impl Default for ScapePrefs {
    fn default() -> Self {
        ScapePrefs { map: true }
    }
}

/// The 3D landscape.
pub(crate) const LANDSCAPE: ModeId = ModeId::new("Landscape");
/// The 3D view after SGI's File System Navigator.
pub(crate) const FSN: ModeId = ModeId::new("Fsn");

/// A block seen from above its corner.
fn fsn_icon(p: &mut Pen<'_>) {
    p.outline(&[(0.0, -7.0), (6.0, -4.0), (0.0, -1.0), (-6.0, -4.0)]);
    p.polyline(&[(-6.0, -4.0), (-6.0, 3.0), (0.0, 6.5), (6.0, 3.0), (6.0, -4.0)]);
    p.line((0.0, -1.0), (0.0, 6.5));
}

/// Two hills under a sun.
fn landscape_icon(p: &mut Pen<'_>) {
    p.outline(&[(-7.5, 6.0), (-2.5, -4.0), (0.5, 1.5), (3.0, -1.5), (7.5, 6.0)]);
    p.circle(4.5, -5.0, 1.8);
}

/// The view's registration.
pub const SPEC: ViewSpec = ViewSpec {
    id: ID,
    modes: &[
        ModeSpec {
            mode: FSN,
            label: filemar_i18n::tr_mark!("cmd.fsn"),
            icon: ModeIcon(fsn_icon),
            submenu: Some(filemar_view::view_submenu::ViewSubmenu::ExploreViews),
            part: filemar_view::view_submenu::SubmenuPart::First,
        },
        ModeSpec {
            mode: LANDSCAPE,
            label: filemar_i18n::tr_mark!("cmd.landscape"),
            icon: ModeIcon(landscape_icon),
            submenu: Some(filemar_view::view_submenu::ViewSubmenu::ExploreViews),
            part: filemar_view::view_submenu::SubmenuPart::First,
        },
    ],
    commands: list_view::COMMANDS,
    make: make_of::<Scape>,
    empty: empty_of::<Scape>,
    folder_look: false,
    stays_on_browse: true,
    folder_change: FolderChange::ShowsTheWay,
    marks_type_ahead: true,
    filter_marks: &[FSN],
    deep: filemar_view::registry::DeepUse::Drops,
    groups: filemar_view::registry::GroupUse::Passes,
    settings: None,
    forget_widths: None,
};

/// The scene and what it was built for ([`key_of`]): the block of each shown item (by listing item, for the scene
/// it was found in) and of each scan node (`None`: it has none), and the columns of the shown folder's file field, as
/// of the scene's build (looked up every frame, so not searched for).
#[derive(Default)]
struct Stage {
    scene: Scene,
    built: Option<SceneKey>,
    item_blocks: Built<SceneKey, HashMap<ItemIx, BlockId>>,
    node_blocks: Vec<Option<BlockId>>,
    root_cols: usize,
}

/// The camera and how it moves, the glide into the layout after a prune, the flight waiting for the next folder's
/// scene, whether the camera is in (or flying to) the bird's-eye view, whether the user moved it since it was placed
/// (until then it follows the overview while items stream in), the time of the last walking step and the walking
/// keys held.
#[derive(Default)]
struct Rig {
    camera: Camera,
    motion: Motion,
    glide: Option<Glide>,
    arrival: Option<arrive::Pending>,
    birds_eye: bool,
    moved: bool,
    last_step: Option<f64>,
    keys: input::KeysHeld,
}

/// The folder and the view the camera was placed for (`None`: not placed yet), and the cursor item it last followed.
#[derive(Default)]
struct Placed {
    place: Option<PlacedFor>,
    followed: Option<NamedRef>,
}

/// How the camera moves on its own.
#[derive(Default)]
enum Motion {
    #[default]
    Still,
    Flight(Flight),
    /// The FSN view's ride along a wire.
    Ride(Travel),
}

/// What the camera was placed for.
#[derive(Clone, PartialEq, Eq)]
struct PlacedFor {
    folder: PathBuf,
    mode: ScapeMode,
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

/// What a frame is drawn with: the view's area in the last paint (window coordinates), the painting buffers (kept
/// across frames) of the visible blocks, of the painting order with the moving blocks among them, of the labels,
/// the chosen road's names and the light cones, and the light of the hour the sky was last lit for.
#[derive(Default)]
struct ScapeCanvas {
    area: Rect,
    visible: Vec<Seen<BlockId>>,
    order: Vec<Seen<live::PaintEntry>>,
    labels: Vec<Seen<BlockId>>,
    signs: Vec<Seen<MemberIx>>,
    cones: Vec<Seen<BlockId>>,
    daylight: Option<Lit>,
}

/// The light of the hour, worked out for one minute (counted since the Unix epoch).
#[derive(Clone, Copy)]
struct Lit {
    minute: i64,
    day: crate::model::Daylight,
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

/// The view's state: the composition root of its parts, which do the work; its own functions route between them.
#[derive(Default)]
pub(crate) struct Scape {
    /// The settings as the view reads them, from the last `settings_changed`.
    prefs: prefs::Prefs,
    stage: Stage,
    rig: Rig,
    placed: Placed,
    survey: Survey,
    /// The block under the pointer.
    hover: Hover<BlockId>,
    /// The platform a drag hovers over and the button held down.
    drops: DropState<BlockId, input::Press>,
    /// Picked items of the subfolder scan (scan nodes).
    picked: picked::Picked,
    paint: ScapeCanvas,
    fx: Effects,
    fsn: FsnState,
}

/// What a scene is built from.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct SceneKey {
    /// The version of the shown items.
    view: u64,
    /// What an item index means.
    index: IndexStamp,
    /// The version of the scan and the hinterland.
    tree: u64,
    /// How many folder sizes are calculated.
    sized: usize,
    mode: ScapeMode,
    /// The version of the pruned folders.
    prune: u64,
}

impl SceneKey {
    /// Whether only the pruned folders changed from `self` to `new`.
    fn differs_only_in_prune(&self, new: &SceneKey) -> bool {
        self.prune != new.prune && SceneKey { prune: new.prune, ..*self } == *new
    }
}

/// What the scene of the list as it is now is built from.
fn key_of(vcx: &ViewRead<'_>, survey: &Survey, fsn: &FsnState) -> SceneKey {
    SceneKey {
        view: vcx.core.shown().version(),
        index: vcx.core.content().index_stamp(),
        tree: survey.tree_version,
        sized: vcx.status().sized_folders,
        mode: ScapeMode::ruling(vcx.core.mode()),
        prune: fsn.prune_version,
    }
}

/// Whether a 3D view shows the list: the landscape or the FSN view, which share this machinery.
fn is_landscape(vcx: &ViewRead<'_>) -> bool {
    ScapeMode::of(vcx.core.mode()).is_some()
}

impl ScapeCanvas {
    /// The projection of `camera` onto the view's area.
    fn projector(&self, camera: &Camera) -> Projector {
        let a = self.area;
        Projector::new(camera, [a.min.x, a.min.y], [a.width(), a.height()])
    }

    /// The light of the hour now (worked out once a minute).
    fn daylight(&mut self) -> crate::model::Daylight {
        let now = Timestamp::now();
        let minute = now.unix() / 60;
        match self.daylight {
            Some(lit) if lit.minute == minute => lit.day,
            Some(_) | None => {
                let day = model::daylight(model::local_hour(now));
                self.daylight = Some(Lit { minute, day });
                day
            }
        }
    }
}

impl Scape {
    /// What the scene of the list as it is now is built from.
    fn key(&self, vcx: &ViewRead<'_>) -> SceneKey {
        key_of(vcx, &self.survey, &self.fsn)
    }

    /// The block under the window point `p` (the overview map covers what lies behind it).
    fn pick(&self, p: V2) -> Option<BlockId> {
        if self.fsn.map.contains(p) {
            return None;
        }
        self.stage.pick(&self.paint.projector(&self.rig.camera), self.rig.camera.pos, p)
    }
}

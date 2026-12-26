//! The metro map view of the list (`MODE`, its layout in the UI-free [`model`]): the folder tree as a transit network
//! map. The tab's folder becomes the map's top station (the anchor) when the view comes in; browsing to a folder below
//! it (as deep as it was read) keeps the top, the map then shows the way there with the "YOU" tag, browsing anywhere
//! else (also to the anchor's parent) makes that folder the new top. The anchor's subtree is read on a worker
//! ([`scan`]); server folders, search results and virtual folders show only their subfolders from the list. [`paint`]
//! draws a frame, [`input`] handles the mouse (a click selects a station or unfolds a "+n", the wheel scrolls,
//! Shift+wheel sideways, Ctrl+wheel zooms around the pointer, dragging pans, a double click on a station goes there, a
//! middle click opens it in a new tab), [`keys`] the keyboard, [`pick`] what a station stands for (a list item or a
//! picked scanned folder), its tooltip and folding, [`travel`] the stations gliding and "YOU" travelling when the map
//! changes its layout, [`board`] the departures board with the tab's items beside the map, [`states`] the stations'
//! states (cut, folder colors, tags) and the search, [`live`] the watcher's changes and new scans of the same map
//! [`Metro`] only composes these parts and routes the view's calls to them: [`plan`] (the layout), [`camera`] (where it
//! lies on screen), [`geo`] (the frame's geometry over both), [`travel`], the stations' items and picks, [`board`],
//! [`states`] and the scan slot.

mod board;
mod camera;
mod geo;
mod input;
mod keys;
mod list_view;
mod live;
mod model;
mod paint;
mod pick;
mod plan;
mod scan;
mod states;
mod stations;
mod theme;
mod travel;

use filemar_core::settings::ModeId;
use filemar_core::settings::ViewId;
use filemar_fs::tree::{Contents, NodeId, Tree};
use filemar_ui_base::pen::Pen;
use filemar_view::registry::{FolderChange, ModeIcon, ModeSpec, ViewSpec, empty_of, make_of};
use filemar_view::scan_job::Feed;
use filemar_view::view_cx::ViewMut;
use filemar_view::view_parts::{DropState, HitMap, Hover, Picks, ScanSlot};
use std::path::{Path, PathBuf};

/// The view's id, the address of its worker messages.
pub(crate) const ID: ViewId = ViewId::new("metro");
/// Its preferences: its section of the settings.
const PREFS: filemar_core::view_sections::Section<MetroPrefs> = filemar_core::view_sections::Section::new(ID);

#[derive(Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct MetroPrefs {
    /// How the map lies: running from left to right, or hanging from top to bottom; stored as the bool `vertical`.
    #[serde(rename = "vertical", with = "filemar_ui_base::axis::vertical_flag")]
    orientation: filemar_ui_base::axis::Orientation,
    /// Width of the departures board (`None`: the default); stored as a number, 0 for the default.
    #[serde(with = "stored_width")]
    board_width: Option<f32>,
}

/// The stored form of the board's width: a number, 0 for the default.
mod stored_width {
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(width: &Option<f32>, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_f32(width.unwrap_or(0.0))
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f32>, D::Error> {
        let width = f32::deserialize(d)?;
        Ok((width > 0.0).then_some(width))
    }
}

/// The view's mode.
pub(crate) const MODE: ModeId = ModeId::new("Metro");

/// A line with a bend between two stations and a branch to a third.
fn icon(p: &mut Pen<'_>) {
    p.circle(-5.0, -4.5, 2.0);
    p.circle(5.0, 4.5, 2.0);
    p.polyline(&[(-3.0, -4.5), (0.5, -4.5), (5.0, 0.0), (5.0, 2.5)]);
    p.line((-5.0, -2.5), (-5.0, 3.0));
    p.fill_circle(-5.0, 4.5, 1.8);
}

/// The view's registration.
pub const SPEC: ViewSpec = ViewSpec {
    id: ID,
    modes: &[ModeSpec {
        mode: MODE,
        label: filemar_i18n::tr_mark!("cmd.metro"),
        icon: ModeIcon(icon),
        submenu: Some(filemar_view::view_submenu::ViewSubmenu::ExploreViews),
        part: filemar_view::view_submenu::SubmenuPart::First,
    }],
    commands: list_view::COMMANDS,
    make: make_of::<Metro>,
    empty: empty_of::<Metro>,
    folder_look: false,
    stays_on_browse: false,
    folder_change: FolderChange::TurnsPage,
    marks_type_ahead: true,
    filter_marks: &[],
    deep: filemar_view::registry::DeepUse::Drops,
    groups: filemar_view::registry::GroupUse::Passes,
    settings: None,
    forget_widths: None,
};

/// The map's top folder (the anchor) and the tree read below it (`None` while it is read), counted by arrival.
type Slot = ScanSlot<Tree, scan::ScanState>;

#[derive(Default)]
pub(crate) struct Metro {
    /// The view's own preferences (its section of the settings), from the last `settings_changed`.
    prefs: std::sync::Arc<MetroPrefs>,
    slot: Slot,
    plan: plan::Plan,
    camera: camera::Camera,
    travel: travel::Travel,
    stations: pick::StationItems,
    /// The keyboard focus's folder (a tree node).
    picks: Picks<NodeId>,
    /// The station under the pointer, and the node of the one whose tooltip shows with its circle on screen.
    hover: Hover<model::StationId, NodeId>,
    /// The map's area and the "+n" counts on screen (the last frame's).
    counts: HitMap<geo::CountHit>,
    /// The station a drag is over (a drop goes into its folder), and the left button held on the map.
    drops: DropState<model::StationId, input::Press>,
    board: board::Board,
    states: states::States,
    search: states::Search,
}

impl Metro {
    /// The geometry of the map as it is now.
    fn geo(&self) -> geo::Geo<'_> {
        geo::Geo { plan: &self.plan, camera: &self.camera, travel: &self.travel, area: self.counts.area() }
    }

    /// Keeps the anchor fitting the tab's folder (each paint): a folder on the map keeps it, any other becomes the
    /// new top; the tree of a folder that is not scanned follows the list. Showing or hiding hidden items and a
    /// refresh read the same anchor's tree again, which keeps the map until the new tree arrives.
    fn sync_anchor(&mut self, vcx: &mut ViewMut<'_>, cx: &gpui::App) {
        let feed = vcx.feed();
        let hidden = vcx.host().prefs(cx).hidden;
        let keep = match (self.slot.root(), self.slot.model()) {
            (Some(a), _) if feed == Feed::List => a == vcx.core.folder(),
            (Some(a), None) => vcx.core.folder().starts_with(a),
            (Some(a), Some(tree)) => node_of(tree, a, vcx.core.folder()).is_some(),
            (None, _) => false,
        };
        let (stamp, refreshes) = (vcx.built_stamp(), vcx.core.content().refresh_generation());
        let fits = scan::fits_list(self.slot.job(), feed, hidden, stamp, refreshes);
        if !keep {
            self.slot.set_root(vcx.core.folder().to_path_buf());
            self.plan.reset();
            self.stations.clear_picked();
            self.picks.set_cursor(None);
            self.hover.set(None, self.hover.tip());
            self.travel.reset();
        }
        if (!keep || !fits)
            && let Some((run, anchor, tree)) = scan::start(&mut self.slot, vcx, feed, hidden)
        {
            self.receive_tree(run, anchor, tree, Vec::new());
        }
    }
}

/// The path of tree node `node` below the anchor of `slot`.
fn node_path(slot: &Slot, node: NodeId) -> Option<PathBuf> {
    let (anchor, tree) = (slot.root()?, slot.get()?);
    let chain: Vec<NodeId> = tree.ancestry(node).take_while(|&n| n != model::TOP_NODE).collect();
    let mut path = anchor.to_path_buf();
    for &n in chain.iter().rev() {
        path.push(tree.os_name(n));
    }
    Some(path)
}

/// The tree node of `path` (the anchor or a folder below it), if read.
fn node_of(tree: &Tree, anchor: &Path, path: &Path) -> Option<NodeId> {
    let mut node = model::TOP_NODE;
    for part in path.strip_prefix(anchor).ok()?.iter() {
        let mut dirs = tree[node].contents().map(Contents::folders).unwrap_or_default();
        node = dirs.find(|&c| tree.os_name(c) == part)?;
    }
    Some(node)
}

/// The top station's name: the anchor's folder name, a drive's root as its path (`None` without an anchor, or
/// where the name is not text).
fn top_name(slot: &Slot) -> Option<&str> {
    let anchor = slot.root()?;
    anchor.file_name().unwrap_or(anchor.as_os_str()).to_str()
}

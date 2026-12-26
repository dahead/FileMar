//! The space views of the list (icicle, treemap and sunburst; UI-free [`model`]): the sizes below the tab's folder from
//! one scan of the Disk usage kind ([`scan`]). The tab's folder becomes the view's root when it comes in; browsing to a
//! folder below the root keeps it and moves the focus (the folder the chart shows whole) there with a glide, browsing
//! anywhere else makes that folder the new root and scans it. Server folders, search results and virtual folders show a
//! flat chart of the list's items. [`pick`] maps nodes to the list's items and keeps the picked deeper ones, [`paint`]
//! paints a frame with [`icicle`]'s rows, [`treemap`]'s rectangles or [`sunburst`]'s rings and its side list
//! ([`sun_list`]), [`input`] handles mouse and keyboard.

mod colors;
mod framing;
mod icicle;
mod input;
mod list_view;
mod model;
mod paint;
mod pick;
mod scan;
mod sun_list;
mod sunburst;
mod theme;
mod treemap;

use crate::model::{Chart, Piece};
use crate::theme as ts;
use filemar_core::settings::ModeId;
use filemar_core::settings::ViewId;
use filemar_core::zoom::ZoomStep;
use filemar_fs::path::Place;
use filemar_fs::usage::UsageId;
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::geom::{Rect, V2};
use filemar_ui_base::pen::Pen;
use filemar_view::registry::{FolderChange, ModeIcon, ModeSpec, ViewSpec, empty_of, make_of};
use filemar_view::scan_job::{Feed, ScanJob, Source};
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_parts::{DropState, HitMap, Hover, Picks, ScanSlot};
use std::path::PathBuf;

pub(crate) use scan::SpaceMsg;

/// The view's id, the address of its worker messages.
pub(crate) const ID: ViewId = ViewId::new("space");

/// The three charts of the sizes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpaceLayout {
    /// Rows of bars, one row per level.
    Icicle,
    /// Nested rectangles.
    Treemap,
    /// Rings, one per level.
    Sunburst,
}

impl SpaceLayout {
    const ICICLE: ModeId = ModeId::new("Icicle");
    const TREEMAP: ModeId = ModeId::new("Treemap");
    const SUNBURST: ModeId = ModeId::new("Sunburst");

    /// The view mode the chart is chosen as.
    const fn mode(self) -> ModeId {
        match self {
            SpaceLayout::Icicle => Self::ICICLE,
            SpaceLayout::Treemap => Self::TREEMAP,
            SpaceLayout::Sunburst => Self::SUNBURST,
        }
    }

    /// The chart of view mode `mode` (`None`: a mode of another view).
    pub(crate) fn of(mode: ModeId) -> Option<SpaceLayout> {
        match mode {
            Self::ICICLE => Some(SpaceLayout::Icicle),
            Self::TREEMAP => Some(SpaceLayout::Treemap),
            Self::SUNBURST => Some(SpaceLayout::Sunburst),
            _ => None,
        }
    }

    /// Whether the chart zooms along its rows (the treemap and the sunburst always show the focus whole).
    pub(crate) fn zooms(self) -> bool {
        match self {
            SpaceLayout::Icicle => true,
            SpaceLayout::Treemap | SpaceLayout::Sunburst => false,
        }
    }

    /// The chart in small.
    const fn icon(self) -> ModeIcon {
        match self {
            SpaceLayout::Icicle => ModeIcon(icicle_icon),
            SpaceLayout::Treemap => ModeIcon(treemap_icon),
            SpaceLayout::Sunburst => ModeIcon(sunburst_icon),
        }
    }

    const fn spec(self, label: &'static str) -> ModeSpec {
        ModeSpec {
            mode: self.mode(),
            label,
            icon: self.icon(),
            submenu: Some(filemar_view::view_submenu::ViewSubmenu::DataViews),
            part: filemar_view::view_submenu::SubmenuPart::First,
        }
    }
}

/// Three rows of bars, each row split finer than the one above.
fn icicle_icon(p: &mut Pen<'_>) {
    p.rect(0.0, -5.0, 14.0, 3.6);
    p.rect(-3.0, 0.0, 8.0, 3.6);
    p.rect(4.5, 0.0, 5.0, 3.6);
    p.rect(-5.0, 5.0, 4.0, 3.6);
    p.rect(-0.5, 5.0, 3.0, 3.6);
}

/// A square split into nested rectangles.
fn treemap_icon(p: &mut Pen<'_>) {
    p.rect(0.0, 0.0, 14.0, 14.0);
    p.line((-1.0, -7.0), (-1.0, 7.0));
    p.line((-1.0, 1.0), (7.0, 1.0));
    p.line((3.0, 1.0), (3.0, 7.0));
}

/// A hub and a ring around it, the ring cut into arcs.
fn sunburst_icon(p: &mut Pen<'_>) {
    p.circle(0.0, 0.0, 2.5);
    p.circle(0.0, 0.0, 6.8);
    for angle in [0.3_f32, 1.9, 3.4, 4.6] {
        let (dx, dy) = (angle.cos(), angle.sin());
        p.line((dx * 2.5, dy * 2.5), (dx * 6.8, dy * 6.8));
    }
}

/// The view's registration.
pub const SPEC: ViewSpec = ViewSpec {
    id: ID,
    modes: &[
        SpaceLayout::Icicle.spec(filemar_i18n::tr_mark!("cmd.icicle")),
        SpaceLayout::Treemap.spec(filemar_i18n::tr_mark!("cmd.treemap")),
        SpaceLayout::Sunburst.spec(filemar_i18n::tr_mark!("cmd.sunburst")),
    ],
    commands: &[],
    make: make_of::<Space>,
    empty: empty_of::<Space>,
    folder_look: false,
    stays_on_browse: false,
    folder_change: FolderChange::TurnsPage,
    marks_type_ahead: false,
    filter_marks: &[],
    deep: filemar_view::registry::DeepUse::Drops,
    groups: filemar_view::registry::GroupUse::Passes,
    settings: None,
    forget_widths: None,
};

/// Something the last frame drew: where it is on screen and what it is.
#[derive(Clone, Copy)]
struct Hit {
    /// Its rectangle, or (an arc) the bounding box of the arc.
    rect: Rect,
    on: HitOn,
}

/// What a [`Hit`] is, by the chart that drew it.
#[derive(Clone, Copy)]
enum HitOn {
    /// A bar of the icicle.
    Bar(Piece),
    /// A rectangle of the treemap.
    Tile(treemap::Tile),
    /// An arc of the sunburst around its center; the pointer is on it where it lies inside the arc.
    Arc { piece: Piece, arc: sunburst::Sector },
    /// A row of the sunburst's side list.
    Row(sun_list::SideRow),
}

impl Hit {
    /// What it stands for.
    fn piece(&self) -> Piece {
        match self.on {
            HitOn::Bar(piece) | HitOn::Arc { piece, .. } => piece,
            HitOn::Tile(tile) => Piece::Node(tile.node),
            HitOn::Row(row) => Piece::Node(row.node),
        }
    }

    /// The node it stands for (`None` for a tail).
    fn node(&self) -> Option<UsageId> {
        self.piece().node()
    }

    fn arc(&self) -> Option<sunburst::Sector> {
        match self.on {
            HitOn::Arc { arc, .. } => Some(arc),
            HitOn::Bar(_) | HitOn::Tile(_) | HitOn::Row(_) => None,
        }
    }

    /// Whether the screen point `p`, which is `polar` around the sunburst's center, lies on it.
    fn holds(&self, p: V2, polar: sunburst::Polar) -> bool {
        self.rect.contains(p) && self.arc().is_none_or(|a| a.contains(polar))
    }
}

/// A number of its own for the tooltip of every piece, which the window tells the view's tooltips apart by: even
/// for a node, odd for a tail (its folder's).
fn tip_number(piece: Piece) -> u64 {
    match piece {
        Piece::Node(node) => u64::from(node.as_u32()) << 1,
        Piece::Tail(tail) => (u64::from(tail.parent.as_u32()) << 1) | 1,
    }
}

#[derive(Default)]
pub(crate) struct Space {
    /// The scanned folder and its tree (`None` while the first scan runs), counted by arrival.
    /// The tree comes with its spans ([`Chart`]): without a tree there are none to look a node up in.
    slot: ScanSlot<Chart, ScanJob<Source>>,
    nodes: pick::NodeItems,
    colors: colors::NodeColors,
    framing: framing::Framing,
    /// The hovered node, and the tooltip: the rectangle of the piece under the pointer and the piece.
    hover: Hover<UsageId, Piece>,
    /// The keyboard focus, and the list's cursor item it last followed.
    picks: Picks<UsageId>,
    /// The chart's area and what the last frame drew.
    map: HitMap<Hit>,
    /// The folder node a drag is over, and the press waiting for its release.
    drops: DropState<UsageId, input::Press>,
    tiles: treemap::Tiles,
    rings: sunburst::Rings,
    side: sun_list::SideList,
}

impl Space {
    /// How deep `node` lies below the root (0 without a tree).
    fn depth(&self, node: UsageId) -> u16 {
        self.slot.get().map_or(0, |chart| chart.spans().depth(node))
    }

    /// What this frame shows of the rows: the window, the top row and whether a glide still runs.
    fn current(&self, now: f64, duration: f32) -> framing::Framed {
        self.framing.current(now, duration, f32::from(self.depth(self.framing.focus())))
    }

    /// Moves the focus to `node`, gliding from where the chart is now.
    fn set_focus(&mut self, node: UsageId, now: f64, duration: f32) {
        let Some(tree) = self.slot.model().cloned() else { return };
        let from = self.current(now, duration);
        let base = model::common_ancestor(&tree, tree.spans(), self.framing.base(from.gliding), node);
        self.tiles.begin_zoom(&tree, self.map.hits(), self.framing.focus(), node, now, duration);
        self.framing.glide_to(node, from, now, duration, base, tree.spans());
        self.side.show(node);
    }

    /// Zooms along the rows by `factor` around the screen x `x` (without a tree there is nothing to zoom).
    fn zoom_at(&mut self, factor: f64, x: f32) {
        let Some(tree) = self.slot.model().cloned() else { return };
        let area = self.map.area();
        let along = f64::from(((x - area.left()) / area.width().max(1.0)).clamp(0.0, 1.0));
        self.framing.zoom_at(tree.spans(), factor, along);
    }

    /// Pans the zoomed rows by `dx` pixels.
    fn pan(&mut self, dx: f32) {
        let Some(tree) = self.slot.model().cloned() else { return };
        let window = self.framing.window();
        let by = window.width() * f64::from(dx / self.map.area().width().max(1.0));
        self.framing.clamp_window(tree.spans(), window.shifted(-by));
    }

    /// The bar, tile, arc or side list row under screen point `p`.
    fn hit(&self, p: V2) -> Option<Hit> {
        let polar = sunburst::Polar::of(self.rings.center(), p);
        self.map.hits().iter().rev().find(|h| h.holds(p, polar)).copied()
    }

    /// The bar of `node` drawn in the last frame (in the sunburst its side list row where it has one, else the
    /// bounding box of its arc).
    fn rect_of(&self, node: UsageId) -> Option<Rect> {
        let of_node = || self.map.hits().iter().filter(|h| h.node() == Some(node));
        of_node().find(|h| h.arc().is_none()).or_else(|| of_node().next()).map(|h| h.rect)
    }
}

impl Space {
    /// The tooltip to show: the hovered bar on screen and the piece it tells of.
    pub(crate) fn tip_spot(&self, vcx: &ViewRead<'_>) -> Option<(Rect, Piece)> {
        SpaceLayout::of(vcx.core.mode())?;
        self.hover.tip()
    }

    /// The watcher changed the shown folder: the space views patch its level once their scan is done.
    pub(crate) fn changes(&mut self, changed: bool) {
        self.slot.changes(changed);
    }

    /// One zoom step along the icicle's rows around the middle (Ctrl+Plus, Ctrl+Minus; the other space views do not
    /// zoom).
    pub(crate) fn zoom_step(&mut self, vcx: &mut ViewMut<'_>, step: ZoomStep) {
        if !SpaceLayout::of(vcx.core.mode()).is_some_and(SpaceLayout::zooms) {
            return;
        }
        let factor = match step {
            ZoomStep::In => ts::ZOOM_STEP,
            ZoomStep::Out => 1.0 / ts::ZOOM_STEP,
        };
        let x = self.map.area().center().x;
        self.zoom_at(factor, x);
        vcx.notify();
    }

    /// Whether the icicle's rows are zoomed: they show less than the whole focus (never before the tree is there).
    pub(crate) fn zoomed(&self) -> bool {
        self.slot.get().is_some_and(|chart| !self.framing.fitted(chart.spans()))
    }

    /// Back to the zoom the icicle starts with: its rows show the whole focus (the other space views do not zoom).
    pub(crate) fn zoom_reset(&mut self, vcx: &mut ViewMut<'_>) {
        if !SpaceLayout::of(vcx.core.mode()).is_some_and(SpaceLayout::zooms) {
            return;
        }
        if let Some(tree) = self.slot.model().cloned() {
            self.framing.fit_window(tree.spans());
            vcx.notify();
        }
    }

    /// The place a folder `node` opens as: a list item's, else the one its path in the tree names.
    fn place(&self, vcx: &ViewRead<'_>, node: UsageId) -> Option<Place> {
        match self.item(vcx, node) {
            Some(item) => vcx.item_place(item),
            None => vcx.place_at(&self.path(vcx, node)?),
        }
    }

    /// The path of `node` (in a flat tree its list item's, which may lie in a subfolder of search results).
    fn path(&self, vcx: &ViewRead<'_>, node: UsageId) -> Option<PathBuf> {
        let tree = self.slot.get()?;
        tree.get(node)?;
        if node == UsageId::ROOT || !self.nodes.is_flat() {
            return Some(tree.path(node));
        }
        // Taken from the list's items: an older list's items stand for nothing now.
        let flat = self.nodes.flat(vcx.core.content().index_stamp())?;
        match flat.item(node).filter(|&item| vcx.core.listing().contains(item)) {
            Some(item) => vcx.item_location(item).map(|f| f.to_path_buf()),
            None => Some(tree.path(node)),
        }
    }

    /// Keeps the root fitting the tab's folder (each paint): a folder below the root keeps it and becomes the focus,
    /// any other becomes the new root and is scanned. A refresh scans the same root again; a change the watcher saw
    /// patches the tab's folder's level (once the running scan is done and the list is read); the chart stays until
    /// the new tree arrives.
    fn sync(&mut self, vcx: &mut ViewMut<'_>, cx: &gpui::App, now: f64, duration: f32) {
        let feed = vcx.feed();
        let keep = match (self.slot.root(), self.slot.model()) {
            (Some(r), _) if feed == Feed::List => r == vcx.core.folder(),
            (Some(r), None) => vcx.core.folder().starts_with(r),
            (Some(_), Some(tree)) => model::node_of(tree, vcx.core.folder()).is_some(),
            (None, _) => false,
        };
        if !keep {
            self.slot.set_root(vcx.core.folder().to_path_buf());
            self.nodes.clear_picked();
            self.picks.set_cursor(None);
            self.hover.set(None, self.hover.tip());
            self.framing.reset();
            self.side.show(UsageId::ROOT);
            self.scan(vcx, feed);
        } else if !self.slot.job().fits(Source::of(feed, vcx.built_stamp(), vcx.core.content().refresh_generation())) {
            self.slot.set_stale(false);
            self.scan(vcx, feed);
        } else if self.slot.is_stale() && !self.slot.job().running() && feed == Feed::Disk && !vcx.is_loading() {
            self.slot.set_stale(false);
            self.patch(vcx);
        }
        if let Some(tree) = self.slot.model().cloned() {
            let focus = model::node_of(&tree, vcx.core.folder()).unwrap_or(UsageId::ROOT);
            if focus != self.framing.focus() {
                self.set_focus(focus, now, duration);
            }
            self.colors.sync(&tree, self.slot.arrivals(), &vcx.host().prefs(cx).folder_colors);
        }
    }

    /// The folder color of `node`.
    fn color(&self, node: UsageId) -> Option<gpui::Rgba> {
        let c = self.colors.get(node)?;
        Some(c.to_rgba())
    }

    /// What the status bar says of a space view: the running scan's totals, else the focus's size and files.
    pub(crate) fn status_line(&self, vcx: &ViewRead<'_>) -> Option<String> {
        use filemar_ui_base::format::{size_human, thousands};
        SpaceLayout::of(vcx.core.mode())?;
        let (mut size, mut files) = (String::new(), String::new());
        if let Some(p) = self.slot.job().progress() {
            size_human(p.bytes, &mut size);
            thousands(p.files, &mut files);
            return Some(filemar_i18n::tf!("disk.scanning_files", size, files));
        }
        let tree = self.slot.get()?;
        let n = tree.get(self.framing.focus())?;
        size_human(n.size, &mut size);
        thousands(n.files, &mut files);
        Some(filemar_i18n::tf!("disk.size_in_files", size, files))
    }
}

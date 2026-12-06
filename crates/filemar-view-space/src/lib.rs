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

use crate::model::{NONE, Spans};
use crate::theme as ts;
use filemar_core::settings::ModeId;
use filemar_core::settings::ViewId;
use filemar_core::zoom::ZoomStep;
use filemar_fs::path::Place;
use filemar_fs::usage::{UsageId, UsageTree};
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::geom::Rect;
use filemar_view::registry::{ModeSpec, ViewSpec, empty_of, make_of};
use filemar_view::scan_job::{Feed, ScanJob, Source};
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_parts::{DropState, HitMap, Hover, Picks, ScanSlot};
use std::path::PathBuf;

pub(crate) use scan::SpaceMsg;

/// The view's id, the address of its worker messages.
pub(crate) const ID: ViewId = ViewId::new("space");

/// The sizes as rows of bars, one row per level.
pub(crate) const ICICLE: ModeId = ModeId::new("Icicle");
/// The sizes as nested rectangles.
pub(crate) const TREEMAP: ModeId = ModeId::new("Treemap");
/// The sizes as rings, one per level.
pub(crate) const SUNBURST: ModeId = ModeId::new("Sunburst");

/// The view's registration.
pub const SPEC: ViewSpec = ViewSpec {
    id: ID,
    modes: &[
        ModeSpec {
            mode: ICICLE,
            label: filemar_i18n::tr_mark!("cmd.icicle"),
            submenu: Some(filemar_view::view_submenu::ViewSubmenu::DataViews),
            part: filemar_view::view_submenu::SubmenuPart::First,
        },
        ModeSpec {
            mode: TREEMAP,
            label: filemar_i18n::tr_mark!("cmd.treemap"),
            submenu: Some(filemar_view::view_submenu::ViewSubmenu::DataViews),
            part: filemar_view::view_submenu::SubmenuPart::First,
        },
        ModeSpec {
            mode: SUNBURST,
            label: filemar_i18n::tr_mark!("cmd.sunburst"),
            submenu: Some(filemar_view::view_submenu::ViewSubmenu::DataViews),
            part: filemar_view::view_submenu::SubmenuPart::First,
        },
    ],
    commands: &[],
    make: make_of::<Space>,
    empty: empty_of::<Space>,
    folder_look: false,
    stays_on_browse: false,
    marks_type_ahead: false,
    filter_marks: &[],
    deep: filemar_view::registry::DeepUse::Drops,
    settings: None,
};

/// A drawn node of the last frame: where it is on screen, the node ([`NONE`]: the tail of `parent`'s smallest
/// children).
#[derive(Clone, Copy)]
struct Hit {
    /// The node's rectangle, or (sunburst) the bounding box of its arc.
    rect: Rect,
    node: UsageId,
    /// The folder `node` is in ([`NONE`] for the root).
    parent: UsageId,
    /// Levels below the focus, and (treemap) whether its children are laid out inside it.
    level: u16,
    opened: bool,
    /// For a tail: where its children start in `parent`'s children (they run to the end); else 0.
    tail: u32,
    /// The sunburst's arc of the node around [`Space::center`]: radii from the center and angles (radians clockwise
    /// from 12 o'clock); the pointer is on the node where it lies inside the arc.
    arc: Option<sunburst::Sector>,
}

#[derive(Default)]
pub(crate) struct Space {
    /// The scanned folder and its tree (`None` while the first scan runs), counted by arrival.
    slot: ScanSlot<UsageTree, ScanJob<Source>>,
    spans: Spans,
    nodes: pick::NodeItems,
    colors: colors::NodeColors,
    framing: framing::Framing,
    /// The hovered node, and its tooltip: its rectangle, the node and (for a tail) the parent and where it starts.
    hover: Hover<UsageId, (UsageId, UsageId, u32)>,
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
    fn depth(&self, node: UsageId) -> u16 {
        self.spans.depth.get(node.index()).copied().unwrap_or(0)
    }

    /// The window and the top row (a depth below the root) in this frame, and whether a glide still runs.
    fn current(&self, now: f64, duration: f32) -> ((f64, f64), f32, bool) {
        self.framing.current(now, duration, f32::from(self.depth(self.framing.focus())))
    }

    /// Moves the focus to `node`, gliding from where the chart is now.
    fn set_focus(&mut self, node: UsageId, now: f64, duration: f32) {
        let Some(tree) = self.slot.model().cloned() else { return };
        let (from, from_top, gliding) = self.current(now, duration);
        let base = model::common_ancestor(&tree, &self.spans, self.framing.base(gliding), node);
        self.tiles.begin_zoom(&tree, self.map.hits(), self.framing.focus(), node, now, duration);
        self.framing.glide_to(node, (from, from_top), now, duration, base, &self.spans);
        self.side.show(node);
    }

    /// The node the rows are laid out from in this frame.
    fn base(&self, gliding: bool) -> UsageId {
        self.framing.base(gliding)
    }

    /// Zooms along the rows by `factor` around the screen x `x`.
    fn zoom_at(&mut self, factor: f64, x: f32) {
        let area = self.map.area();
        let along = f64::from(((x - area.left()) / area.width().max(1.0)).clamp(0.0, 1.0));
        self.framing.zoom_at(&self.spans, factor, along);
    }

    /// Pans the zoomed rows by `dx` pixels.
    fn pan(&mut self, dx: f32) {
        let (a, b) = self.framing.window();
        let d = (b - a) * f64::from(dx / self.map.area().width().max(1.0));
        self.framing.clamp_window(&self.spans, a - d, b - d);
    }

    /// The node of the bar, tile, arc or side list row under screen point `p`.
    fn hit(&self, p: filemar_ui_base::geom::V2) -> Option<Hit> {
        let polar = sunburst::polar(self.rings.center(), p);
        let on = |h: &&Hit| h.rect.contains(p) && h.arc.is_none_or(|a| a.contains(polar));
        self.map.hits().iter().rev().find(on).copied()
    }

    /// The bar of `node` drawn in the last frame (in the sunburst its side list row where it has one, else the
    /// bounding box of its arc).
    fn rect_of(&self, node: UsageId) -> Option<Rect> {
        let row = self.map.hits().iter().find(|h| h.node == node && h.arc.is_none());
        row.or_else(|| self.map.hits().iter().find(|h| h.node == node)).map(|h| h.rect)
    }
}

impl Space {
    /// The tooltip to show: the hovered bar on screen and a key that tells it apart (a tail's from its parent).
    pub(crate) fn tip_spot(&self, vcx: &ViewRead<'_>) -> Option<(Rect, usize)> {
        let (rect, (node, parent, _)) =
            self.hover.tip().filter(|_| matches!(vcx.core.mode(), crate::ICICLE | crate::TREEMAP | crate::SUNBURST))?;
        Some((rect, if node == NONE { (1 << 32) | parent.index() } else { node.index() }))
    }

    /// The watcher changed the shown folder: the space views patch its level once their scan is done.
    pub(crate) fn changes(&mut self, changed: bool) {
        self.slot.changes(changed);
    }

    /// One zoom step along the icicle's rows around the middle (Ctrl+Plus, Ctrl+Minus; the other space views do not
    /// zoom).
    pub(crate) fn zoom_step(&mut self, vcx: &mut ViewMut<'_>, step: ZoomStep) {
        if vcx.core.mode() != crate::ICICLE {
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
        if node == NONE || tree.get(node).is_none() {
            return None;
        }
        if node == UsageId::ROOT || !self.nodes.is_flat() {
            return Some(tree.path(node));
        }
        // Taken from the list's items: an older list's items stand for nothing now.
        let flat = self.nodes.flat(vcx.core.content().index_stamp())?;
        match flat.get(node.index() - 1) {
            Some(&item) if vcx.core.listing().contains(item) => vcx.item_location(item).map(|f| f.to_path_buf()),
            _ => Some(tree.path(node)),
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
            self.colors.sync(&tree, self.slot.arrivals(), &vcx.host().settings(cx).list.folder_colors);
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
        if !matches!(vcx.core.mode(), crate::ICICLE | crate::TREEMAP | crate::SUNBURST) {
            return None;
        }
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

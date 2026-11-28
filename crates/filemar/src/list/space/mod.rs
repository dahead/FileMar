//! The space views of the list (icicle, treemap and sunburst; core `space`): the sizes below the tab's folder from one scan of the
//! Disk usage kind ([`scan`]). The tab's folder becomes the view's root when it comes in; browsing to a folder below
//! the root keeps it and moves the focus (the folder the chart shows whole) there with a glide, browsing anywhere
//! else makes that folder the new root and scans it. Server folders, search results and virtual folders show a flat
//! chart of the list's items. [`pick`] maps nodes to the list's items and keeps the picked deeper ones, [`paint`]
//! paints a frame with [`icicle`]'s rows, [`treemap`]'s rectangles or [`sunburst`]'s rings and its side list
//! ([`sun_list`]), [`input`] handles mouse and keyboard.

mod icicle;
mod input;
mod list_view;
mod paint;
mod pick;
mod scan;
mod sun_list;
mod sunburst;
mod treemap;

use super::FileList;
use super::built::{Built, ViewStamp};
use super::content::IndexStamp;
use super::geom::Rect;
use super::scan_job::{ScanJob, Source};
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::shared::Shared;
use crate::theme::space as ts;
use filemar_core::disk_usage::UsageTree;
use filemar_core::folder_colors::Rgb;
use filemar_core::listing::ItemIx;
use filemar_core::settings::ViewMode;
use filemar_core::space::{self, NONE, Spans, icicle::Bar};
use std::path::PathBuf;
use std::sync::Arc;

pub(super) use scan::SpaceMsg;

/// A drawn node of the last frame: where it is on screen, the node ([`NONE`]: the tail of `parent`'s smallest
/// children).
#[derive(Clone, Copy)]
struct Hit {
    /// The node's rectangle, or (sunburst) the bounding box of its arc.
    rect: Rect,
    node: u32,
    parent: u32,
    /// Levels below the focus, and (treemap) whether its children are laid out inside it.
    level: u16,
    opened: bool,
    /// For a tail: where its children start in `parent`'s children (they run to the end); else 0.
    tail: u32,
    /// The sunburst's arc of the node around [`Space::center`]: radii from the center and angles (radians clockwise
    /// from 12 o'clock); the pointer is on the node where it lies inside the arc.
    arc: Option<sunburst::Sector>,
}

/// The glide from one focus to another: where the window and the top row were when it started, and when.
#[derive(Clone, Copy, Default)]
struct Glide {
    from: (f64, f64),
    from_top: f32,
    start: f64,
    /// The node the rows are laid out from while gliding (above both foci).
    base: u32,
    active: bool,
}

#[derive(Default)]
pub(super) struct Space {
    /// The scanned folder, and its tree (`None` while the first scan runs).
    root: Option<PathBuf>,
    tree: Option<Arc<UsageTree>>,
    spans: Spans,
    scan: ScanJob<Source>,
    /// Counts the trees that arrived and the refreshes (a refresh scans again).
    trees: u64,
    refreshes: u64,
    /// The watcher changed the tab's folder: its level is patched once the running scan is done.
    stale: bool,
    /// The list item of every node below the root of a flat tree (node `k`: `flat[k - 1]`) and the items it was
    /// taken from; not built for a scanned one.
    flat: Built<IndexStamp, Vec<ItemIx>>,
    /// Every node's folder color, and the tree and color version they were found for.
    colors: Vec<Option<Rgb>>,
    colors_key: Option<(u64, u64)>,
    /// The node of the tab's folder, which the chart shows whole.
    focus: u32,
    glide: Glide,
    /// The part of the root's size the icicle shows across (the focus's span, or less when zoomed along a row).
    window: (f64, f64),
    hovered: Option<u32>,
    /// The keyboard focus, and the list's cursor item it last followed.
    cursor: Option<u32>,
    seen_cursor: Option<ItemIx>,
    /// Picked nodes that are not the list's own items.
    picked: Vec<u32>,
    /// The list item of every node (`None`: none), for the tree (counted by arrival), the focus and the list's items.
    items: Built<(u64, u32, ViewStamp), Vec<Option<ItemIx>>>,
    /// The hovered node's tooltip: its rectangle and node, and (for a tail) the parent and where the tail starts.
    tip: Option<(Rect, u32, u32, u32)>,
    /// The chart's area and what the last frame drew.
    area: Rect,
    bars: Vec<Bar>,
    hits: Vec<Hit>,
    press: Option<input::Press>,
    /// The folder node a drag is over.
    drop: Option<u32>,
    /// The treemap's layout (in the area's own coordinates) and what it was made for, and its zoom into a folder or
    /// out of it.
    cells: Vec<filemar_core::space::treemap::Cell>,
    cells_key: Option<(u64, u32, u32, u32)>,
    zoom: Option<treemap::Zoom>,
    /// The sunburst's center, the reused points of one arc, and its side list (the folder it lists, how far it is
    /// scrolled, where it is).
    center: super::geom::V2,
    ring: Vec<super::geom::V2>,
    listed: u32,
    list_scroll: f32,
    list_area: Rect,
}

impl Space {
    fn depth(&self, node: u32) -> u16 {
        self.spans.depth.get(node as usize).copied().unwrap_or(0)
    }

    /// The window and the top row (a depth below the root) in this frame, and whether a glide still runs.
    fn current(&self, now: f64, duration: f32) -> ((f64, f64), f32, bool) {
        let (to, to_top) = (self.window, f32::from(self.depth(self.focus)));
        let g = &self.glide;
        if !g.active || duration <= 0.0 {
            return (to, to_top, false);
        }
        let t = ((now - g.start) as f32 / duration).clamp(0.0, 1.0);
        if t >= 1.0 {
            return (to, to_top, false);
        }
        let e = 1.0 - (1.0 - t).powi(3);
        let lerp = |a: f64, b: f64| a + (b - a) * f64::from(e);
        ((lerp(g.from.0, to.0), lerp(g.from.1, to.1)), g.from_top + (to_top - g.from_top) * e, true)
    }

    /// Moves the focus to `node`, gliding from where the chart is now.
    fn set_focus(&mut self, node: u32, now: f64, duration: f32) {
        let Some(tree) = self.tree.clone() else { return };
        let (from, from_top, gliding) = self.current(now, duration);
        let base = if gliding { self.glide.base } else { self.focus };
        self.glide = Glide {
            from,
            from_top,
            start: now,
            base: space::common_ancestor(&tree, &self.spans, base, node),
            active: duration > 0.0,
        };
        self.zoom = treemap::Zoom::begin(&tree, &self.hits, self.focus, node, now, duration);
        self.focus = node;
        (self.listed, self.list_scroll) = (node, 0.0);
        self.window = space::icicle::window_of(&self.spans, node);
    }

    /// The node the rows are laid out from in this frame.
    fn base(&self, gliding: bool) -> u32 {
        if gliding { self.glide.base } else { self.focus }
    }

    /// Keeps the window inside the focus's span, `width` wide at most.
    fn clamp_window(&mut self, mut a: f64, mut b: f64) {
        let (fa, fb) = space::icicle::window_of(&self.spans, self.focus);
        let min = (fb - fa) / ts::ZOOM_MAX;
        if b - a > fb - fa {
            (a, b) = (fa, fb);
        }
        if b - a < min {
            let mid = (a + b) / 2.0;
            (a, b) = (mid - min / 2.0, mid + min / 2.0);
        }
        let shift = if a < fa {
            fa - a
        } else if b > fb {
            fb - b
        } else {
            0.0
        };
        self.window = (a + shift, b + shift);
    }

    /// Zooms along the rows by `factor` around the screen x `x`.
    fn zoom_at(&mut self, factor: f64, x: f32) {
        let (a, b) = self.window;
        let along = f64::from(((x - self.area.left()) / self.area.width().max(1.0)).clamp(0.0, 1.0));
        let t = a + (b - a) * along;
        let w = (b - a) / factor;
        self.glide.active = false;
        self.clamp_window(t - w * along, t - w * along + w);
    }

    /// Pans the zoomed rows by `dx` pixels.
    fn pan(&mut self, dx: f32) {
        let (a, b) = self.window;
        let d = (b - a) * f64::from(dx / self.area.width().max(1.0));
        self.clamp_window(a - d, b - d);
    }

    /// The node of the bar, tile, arc or side list row under screen point `p`.
    fn hit(&self, p: super::geom::V2) -> Option<Hit> {
        let polar = sunburst::polar(self.center, p);
        let on = |h: &&Hit| h.rect.contains(p) && h.arc.is_none_or(|a| a.contains(polar));
        self.hits.iter().rev().find(on).copied()
    }

    /// The bar of `node` drawn in the last frame (in the sunburst its side list row where it has one, else the
    /// bounding box of its arc).
    fn rect_of(&self, node: u32) -> Option<Rect> {
        let row = self.hits.iter().find(|h| h.node == node && h.arc.is_none());
        row.or_else(|| self.hits.iter().find(|h| h.node == node)).map(|h| h.rect)
    }
}

impl Space {
    /// The tooltip to show: the hovered bar on screen and a key that tells it apart (a tail's from its parent).
    pub(in crate::list) fn tip_spot(&self, vcx: &ViewRead<'_>) -> Option<(Rect, usize)> {
        let (rect, node, parent, _) = self
            .tip
            .filter(|_| matches!(vcx.core.mode(), ViewMode::Icicle | ViewMode::Treemap | ViewMode::Sunburst))?;
        Some((rect, if node == NONE { (1 << 32) | parent as usize } else { node as usize }))
    }

    /// The list was refreshed: the space views scan again.
    pub(in crate::list) fn refreshed(&mut self) {
        self.refreshes += 1;
    }

    /// The watcher changed the shown folder: the space views patch its level once their scan is done.
    pub(in crate::list) fn changes(&mut self, changed: bool) {
        if changed && self.root.is_some() {
            self.stale = true;
        }
    }

    /// One zoom step along the icicle's rows around the middle (Ctrl+Plus, Ctrl+Minus; the other space views do not
    /// zoom).
    pub(super) fn zoom_step(&mut self, vcx: &mut ViewMut<'_>, larger: bool, cx: &mut gpui::Context<FileList>) {
        if vcx.core.mode() != ViewMode::Icicle {
            return;
        }
        let factor = if larger { ts::ZOOM_STEP } else { 1.0 / ts::ZOOM_STEP };
        let x = self.area.center().x;
        self.zoom_at(factor, x);
        cx.notify();
    }

    /// The path of `node` (in a flat tree its list item's, which may lie in a subfolder of search results).
    fn path(&self, vcx: &ViewRead<'_>, node: u32) -> Option<PathBuf> {
        let tree = self.tree.as_deref()?;
        if node == NONE || node as usize >= tree.nodes.len() {
            return None;
        }
        if node == 0 || self.flat.key().is_none() {
            return Some(tree.path(node));
        }
        // Taken from the list's items: an older list's items stand for nothing now.
        let flat = self.flat.get(vcx.core.index_stamp())?;
        match flat.get(node as usize - 1) {
            Some(&item) if vcx.core.listing.contains(item) => Some(vcx.item_path(item)),
            _ => Some(tree.path(node)),
        }
    }

    /// Keeps the root fitting the tab's folder (each paint): a folder below the root keeps it and becomes the focus,
    /// any other becomes the new root and is scanned. A refresh scans the same root again; a change the watcher saw
    /// patches the tab's folder's level (once the running scan is done and the list is read); the chart stays until
    /// the new tree arrives.
    fn sync(&mut self, vcx: &mut ViewMut<'_>, cx: &gpui::App, now: f64, duration: f32) {
        let local = !vcx.in_search() && vcx.core.has_local_items();
        let keep = match (&self.root, &self.tree) {
            (Some(r), _) if !local => *r == vcx.core.folder(),
            (Some(r), None) => vcx.core.folder().starts_with(r),
            (Some(_), Some(tree)) => space::node_of(tree, vcx.core.folder()).is_some(),
            (None, _) => false,
        };
        if !keep {
            self.root = Some(vcx.core.folder().to_path_buf());
            self.tree = None;
            self.picked.clear();
            (self.cursor, self.hovered, self.focus, self.glide.active, self.stale) = (None, None, 0, false, false);
            (self.listed, self.list_scroll) = (0, 0.0);
            self.scan(vcx, local);
        } else if !self.scan.fits(Source::of(local, vcx.built_stamp(), self.refreshes)) {
            self.stale = false;
            self.scan(vcx, local);
        } else if self.stale && !self.scan.running() && local && !vcx.is_loading() {
            self.stale = false;
            self.patch(vcx);
        }
        if let Some(tree) = self.tree.clone() {
            let focus = space::node_of(&tree, vcx.core.folder()).unwrap_or(0);
            if focus != self.focus {
                self.set_focus(focus, now, duration);
            }
            let colors = &Shared::get(cx).settings.folder_colors;
            let key = (self.trees, colors.version());
            if self.colors_key != Some(key) {
                let below = colors.below(&tree.root);
                self.colors = space::folder_colors(&tree, colors.inherited(&tree.root), &below, colors.case());
                self.colors_key = Some(key);
            }
        }
    }

    /// The folder color of `node`.
    fn color(&self, node: u32) -> Option<gpui::Rgba> {
        let c = self.colors.get(node as usize).copied().flatten()?;
        Some(crate::widgets::controls::rgb(c))
    }

    /// What the status bar says of a space view: the running scan's totals, else the focus's size and files.
    pub(in crate::list) fn status(&self, vcx: &ViewRead<'_>) -> Option<String> {
        use super::format::{size_human, thousands};
        if !matches!(vcx.core.mode(), ViewMode::Icicle | ViewMode::Treemap | ViewMode::Sunburst) {
            return None;
        }
        let (mut size, mut files) = (String::new(), String::new());
        if let Some(p) = self.scan.progress() {
            size_human(p.bytes, &mut size);
            thousands(p.files, &mut files);
            return Some(filemar_core::tf!("disk.scanning_files", size, files));
        }
        let tree = self.tree.as_deref()?;
        let n = tree.nodes.get(self.focus as usize)?;
        size_human(n.size, &mut size);
        thousands(n.files, &mut files);
        Some(filemar_core::tf!("disk.size_in_files", size, files))
    }
}

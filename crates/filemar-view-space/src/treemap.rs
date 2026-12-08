//! One frame of the treemap (layout in `model::treemap`): the focus folder fills the view,
//! areas are sizes, folders nest with a name strip at their top, files are cushioned tiles in their class's color
//! with the name in the middle where it fits. The layout is made once per tree, focus and view size; a frame only
//! maps it to the screen. Browsing into a folder grows it out of its place until it fills the view, going up shrinks
//! the old focus back into its place (a glide, left out with reduced motion).

use super::Space;
use super::{Hit, HitOn};
use crate::model::{self, is_below};
use crate::theme::{self as ts, SpaceColors};
use filemar_fs::tree::FileClass;
use filemar_fs::usage::{self, NodeKind, UsageId, UsageTree};
use filemar_ui_base::color::RgbaExt as _;
use filemar_ui_base::format::size_human;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Align, Painter, Size, faded};
use filemar_ui_base::theme::mix;
use filemar_view::view_cx::ViewMut;

/// The zoom from the old focus `old` to a new one, started at `start`.
#[derive(Clone, Copy)]
struct Zoom {
    way: ZoomWay,
    old: UsageId,
    start: f64,
}

/// Which way a [`Zoom`] goes.
#[derive(Clone, Copy)]
enum ZoomWay {
    /// Into a folder below the old focus: it grows out of `from`, where it (or its nearest folder drawn) was on
    /// screen.
    In { from: Rect },
    /// Out to a folder above the old focus: the old focus shrinks into its place in the new layout.
    Out,
}

impl Zoom {
    /// The zoom from `old` to `new`, if one is below the other and there is something to glide from.
    fn begin(tree: &UsageTree, hits: &[Hit], old: UsageId, new: UsageId, now: f64, duration: f32) -> Option<Zoom> {
        if duration <= 0.0 || old == new || hits.is_empty() {
            return None;
        }
        if is_below(tree, old, new) {
            return Some(Zoom { way: ZoomWay::Out, old, start: now });
        }
        if !is_below(tree, new, old) {
            return None;
        }
        // The new focus, or its nearest folder above it that was drawn.
        let mut n = new;
        let from = loop {
            if let Some(h) = hits.iter().find(|h| h.node() == Some(n)) {
                break h.rect;
            }
            match tree[n].parent {
                Some(parent) if n != old => n = parent,
                _ => return None,
            }
        };
        Some(Zoom { way: ZoomWay::In { from }, old, start: now })
    }
}

fn lerp_rect(a: Rect, b: Rect, t: f32) -> Rect {
    let l = |x: f32, y: f32| x + (y - x) * t;
    Rect::from_min_max(
        v2(l(a.left(), b.left()), l(a.top(), b.top())),
        v2(l(a.right(), b.right()), l(a.bottom(), b.bottom())),
    )
}

/// A rectangle of the treemap on screen: the node, how many levels below the focus it lies, and whether it is a
/// folder whose children are laid out inside it (it has a name strip at its top).
#[derive(Clone, Copy)]
pub(super) struct Tile {
    pub(super) node: UsageId,
    pub(super) depth: u16,
    pub(super) opened: bool,
}

/// What the treemap's layout was made for: the tree (counted by arrival), the focus and the view's size.
#[derive(Clone, Copy, PartialEq)]
struct TilesKey {
    tree: u64,
    focus: UsageId,
    size: V2,
}

/// The treemap's layout (in the area's own coordinates) and what it was made for, and its zoom into a folder or out
/// of it.
#[derive(Default)]
pub(super) struct Tiles {
    cells: Vec<crate::model::TreemapCell>,
    key: Option<TilesKey>,
    zoom: Option<Zoom>,
}

impl Tiles {
    /// The focus moves from `old` to `new`: the zoom between them begins, if there is one.
    pub(super) fn begin_zoom(
        &mut self,
        tree: &UsageTree,
        hits: &[Hit],
        old: UsageId,
        new: UsageId,
        now: f64,
        duration: f32,
    ) {
        self.zoom = Zoom::begin(tree, hits, old, new, now, duration);
    }
}

impl Space {
    /// Lays the treemap out where the tree, focus or view size changed and maps it into the hit list for this frame;
    /// returns whether a zoom still runs.
    pub(super) fn treemap_layout(&mut self, now: f64, duration: f32) -> bool {
        self.map.clear_hits();
        let Some(tree) = self.slot.model().cloned() else { return false };
        let area = self.map.area();
        let key = TilesKey { tree: self.slot.arrivals(), focus: self.framing.focus(), size: area.size() };
        if self.tiles.key != Some(key) {
            let frame = model::TreemapFrame {
                levels: ts::TREEMAP_LEVELS,
                strip: ts::STRIP,
                pad: ts::FRAME,
                open_min: ts::OPEN_MIN,
                area_min: ts::AREA_MIN,
            };
            model::treemap_layout(
                &tree,
                self.framing.focus(),
                usage::Rect { x: 0.0, y: 0.0, width: area.width(), height: area.height() },
                frame,
                &mut self.tiles.cells,
            );
            self.tiles.key = Some(key);
        }
        // Screen point of layout point p: origin + p * scale.
        let (mut origin, mut scale) = (area.min, v2(1.0, 1.0));
        let t = self
            .tiles
            .zoom
            .map_or(1.0, |z| if duration > 0.0 { ((now - z.start) as f32 / duration).min(1.0) } else { 1.0 });
        if t >= 1.0 {
            self.tiles.zoom = None;
        }
        if let Some(z) = self.tiles.zoom {
            let e = 1.0 - (1.0 - t).powi(3);
            let ratio = |a: V2, b: V2| v2(a.x / b.x.max(1e-3), a.y / b.y.max(1e-3));
            match z.way {
                ZoomWay::In { from } => {
                    let r = lerp_rect(from, area, e);
                    (origin, scale) = (r.min, ratio(r.size(), area.size()));
                }
                ZoomWay::Out => {
                    // The old focus (or its nearest folder drawn) in the new layout: it fills the view at first.
                    let mut n = z.old;
                    let cell = loop {
                        if let Some(c) = self.tiles.cells.iter().find(|c| c.node == n) {
                            break Some(c.rect);
                        }
                        match tree[n].parent {
                            Some(parent) if n != self.framing.focus() => n = parent,
                            _ => break None,
                        }
                    };
                    if let Some(usage::Rect { x, y, width: w, height: h }) = cell {
                        let d = Rect::from_min_size(area.min + v2(x, y), v2(w, h));
                        let c = lerp_rect(d, area, e);
                        scale = ratio(area.size(), c.size());
                        origin = area.min + v2((area.left() - c.left()) * scale.x, (area.top() - c.top()) * scale.y);
                    }
                }
            }
        }
        for c in &self.tiles.cells {
            let usage::Rect { x, y, width: w, height: h } = c.rect;
            let rect = Rect::from_min_size(origin + v2(x * scale.x, y * scale.y), v2(w * scale.x, h * scale.y));
            if rect.intersects(area) && rect.width() >= 0.5 && rect.height() >= 0.5 {
                let tile = Tile { node: c.node, depth: c.depth, opened: c.opened };
                self.map.push(Hit { rect, on: HitOn::Tile(tile) });
            }
        }
        self.tiles.zoom.is_some()
    }

    pub(super) fn paint_treemap_cells(&mut self, vcx: &mut ViewMut<'_>, pt: &mut Painter, colors: &SpaceColors) {
        let Some(tree) = self.slot.model().cloned() else { return };
        let hits = self.map.take_hits();
        let hovered = self.hover.hovered();
        let strip = ts::STRIP * self.treemap_scale_y(&hits);
        let black = gpui::Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
        let white = gpui::Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
        let mut size = String::new();
        for h in &hits {
            let HitOn::Tile(Tile { node, depth, opened }) = h.on else { continue };
            let n = &tree[node];
            let mut fill = match &n.kind {
                NodeKind::File(_) => colors.file(crate::model::class(&tree, node).unwrap_or(FileClass::Other)),
                NodeKind::Root | NodeKind::Folder(_) => colors.folder(depth, self.color(node)),
                NodeKind::SmallerFiles => colors.smaller,
            };
            let selected = self.selected(&vcx.read(), node);
            if selected {
                fill = mix(fill, colors.selected, 0.6);
            }
            let head = Rect::from_min_size(h.rect.min, v2(h.rect.width(), strip.min(h.rect.height())));
            if n.kind.is_folder() {
                pt.rect(h.rect, 0.0, fill);
                if opened {
                    pt.rect(head, 0.0, mix(fill, black, 0.12));
                }
            } else {
                let (light, dark) = (mix(fill, white, ts::CUSHION_LIGHT), mix(fill, black, ts::CUSHION_DARK));
                pt.gradient(h.rect, 135.0, light, dark);
            }
            pt.stroke(h.rect, 0.0, ts::GAP, faded(colors.ground, 0.7));
            if hovered == Some(node) {
                pt.rect(h.rect, 0.0, colors.hover);
            } else if opened && hovered.is_some_and(|o| is_below(&tree, o, node)) {
                pt.rect(head, 0.0, colors.hover);
            }
            if selected || self.drops.is_drop(node) {
                pt.stroke(h.rect, 0.0, ts::OUTLINE, colors.selected);
            }
            if vcx.core.viewport().keyboard_focus() && self.picks.is_cursor(node) {
                pt.stroke(h.rect.shrink2(v2(1.0, 1.0)), 0.0, 1.0, colors.focus_ring);
            }
            let ink = (if opened { mix(fill, black, 0.12) } else { fill }).text_on();
            let name = super::pick::node_name(&tree, node);
            size.clear();
            size_human(n.size, &mut size);
            if opened {
                self.treemap_strip_text(pt, head, &name, &size, ink);
            } else {
                treemap_tile_text(pt, h.rect, &name, &size, ink);
            }
        }
        self.map.put_hits(hits);
    }

    /// The vertical scale of the frame (zooming): the focus's drawn height over the view's.
    fn treemap_scale_y(&self, hits: &[Hit]) -> f32 {
        let focus = hits.iter().find(|h| h.node() == Some(self.framing.focus()));
        focus.map_or(1.0, |h| h.rect.height() / self.map.area().height().max(1.0))
    }

    /// A folder's name strip: its name at the left, its size at the right where both fit.
    fn treemap_strip_text(&self, pt: &mut Painter, head: Rect, name: &str, size: &str, ink: gpui::Rgba) {
        let area = self.map.area();
        let left = head.left().max(area.left()) + ts::TEXT_PAD;
        let right = head.right().min(area.right()) - ts::TEXT_PAD;
        if right - left < ts::TEXT_MIN || head.height() < pt.line_height(Size::Small) {
            return;
        }
        let cy = head.center().y;
        let size_line = pt.shape(size, Size::Small, faded(ink, 0.75));
        let size_w = f32::from(size_line.width());
        let full = f32::from(pt.shape(name, Size::Small, ink).width());
        let with_size = full + ts::SIZE_ROOM + size_w <= right - left;
        let room = if with_size { right - left - size_w - ts::SIZE_ROOM } else { right - left };
        let (line, _) = pt.name_line_in(name, Size::Small, ink, room);
        pt.line(&line, left, cy, Size::Small);
        if with_size {
            pt.line(&size_line, right - size_w, cy, Size::Small);
        }
    }
}

/// A tile's name in its middle where it fits, and its size below where the tile is tall enough.
fn treemap_tile_text(pt: &mut Painter, r: Rect, name: &str, size: &str, ink: gpui::Rgba) {
    let room = r.width() - 2.0 * ts::TEXT_PAD;
    if room < ts::TEXT_MIN || r.height() < pt.line_height(Size::Small) + 2.0 {
        return;
    }
    let two = r.height() >= ts::TWO_LINES;
    let line_h = pt.line_height(Size::Small);
    let cy = if two { r.center().y - line_h / 2.0 } else { r.center().y };
    let (line, _) = pt.name_line_in(name, Size::Small, ink, room);
    let w = f32::from(line.width());
    pt.line(&line, r.center().x - w / 2.0, cy, Size::Small);
    if two {
        pt.text(v2(r.center().x, cy + line_h), Align::Center, size, Size::Small, faded(ink, 0.75));
    }
}

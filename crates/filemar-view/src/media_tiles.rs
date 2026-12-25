//! The tiles of the media views (pictures, videos, music): large tiles that touch each other and the list's edges, one per
//! shown item, laid out as the list's own grid, so selecting, the rubber band, dragging, the keyboard and scrolling
//! are the list's rows', and so are the groups of "Group by" with their heads. Shared is the code only: the grid of a
//! tile width and shape ([`tile_grid`]), one paint's
//! set-up of the list's viewport for it ([`lay_out`]), stepping through a view's own table of tile widths
//! ([`TileSizes`]), an item's thumbnail ([`thumbnail`]) and its tile, into which it fades ([`thumbnail_tile`]), a
//! picture in its tile ([`picture`]), the plain tile of a folder or another file ([`plain_tile`]), where a tile's
//! name is edited ([`rename_field`]), a tile's states ([`state_marks`]), the line
//! of text over a hovered tile ([`hover_row`]), the
//! line that shows a place in what the tile plays ([`progress_line`]), the place a click on that line means
//! ([`progress_hit`]), the round button in a tile's middle that plays and pauses ([`play_button`], [`button_hit`],
//! its sign a [`ButtonSign`]) and decoded pixels as an image the window paints ([`bgra_image`]). Every view has its own table of widths, its own shape and its own chosen width.

use crate::layout::Layout;
use crate::paint::{IconCtx, ItemState};
use crate::rows::Frame;
use crate::view_cx::{ViewMut, ViewRead};
use crate::view_host::{Icon, ThumbStamp, Thumbnail};
use crate::view_roles::RenameAt;
use filemar_core::zoom::{ZoomChange, ZoomStep};
use filemar_fs::listing::{FileItem, ItemIx, row_of};
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Painter, Size, faded};
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{RenderImage, Rgba};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// The width of a tile in points as the user chose it by zooming: one step of a view's [`TileSizes`]. The tiles
/// shown are this wide or a little wider, as they fill the list's width.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TileWidth(u32);

impl TileWidth {
    pub const fn points(points: u32) -> TileWidth {
        TileWidth(points)
    }

    pub fn as_points(self) -> f32 {
        self.0 as f32
    }
}

/// A view's zoom steps: its tile widths from the smallest to the largest.
pub struct TileSizes(&'static [TileWidth]);

impl TileSizes {
    /// `steps` in rising order, at least one.
    pub const fn new(steps: &'static [TileWidth]) -> TileSizes {
        assert!(!steps.is_empty());
        TileSizes(steps)
    }

    /// One zoom step from `width`: the next step of the table in that direction (a width between two steps, from
    /// a file another version wrote, moves onto the nearer one that way); `None` at the end of the table.
    pub fn step(&self, width: TileWidth, zoom: ZoomStep) -> Option<TileWidth> {
        match zoom {
            ZoomStep::In => self.0.iter().copied().find(|&s| s > width),
            ZoomStep::Out => self.0.iter().copied().rev().find(|&s| s < width),
        }
    }

    /// `width` after `change`, `standard` being the width the view starts with; `None` where nothing changes (the
    /// end of the table, or the standard width already).
    pub fn change(&self, width: TileWidth, standard: TileWidth, change: ZoomChange) -> Option<TileWidth> {
        match change {
            ZoomChange::Step(step) => self.step(width, step),
            ZoomChange::Reset => Some(self.clamp(standard)).filter(|&standard| standard != width),
        }
    }

    /// `width` limited to the table's range.
    pub fn clamp(&self, width: TileWidth) -> TileWidth {
        width.clamp(self.0[0], self.0[self.0.len() - 1])
    }
}

/// The shape of a view's tiles: how many parts wide and how many high.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TileShape {
    across: f32,
    down: f32,
}

impl TileShape {
    /// A video's picture: 16 wide, 9 high.
    pub const WIDE: TileShape = TileShape { across: 16.0, down: 9.0 };
    pub const SQUARE: TileShape = TileShape { across: 1.0, down: 1.0 };

    /// The height of a tile `width` wide.
    fn height(self, width: f32) -> f32 {
        width * self.down / self.across
    }
}

/// The grid of tiles of `shape` in a list `width` wide: as many in a line as are at least `tile` wide (one where
/// the list is narrower), each stretched so the line fills the list; each group of the shown order ("Group by")
/// starts a new line below its head.
pub fn tile_grid(vcx: &ViewMut<'_>, width: f32, tile: TileWidth, shape: TileShape) -> Layout {
    let cols = ((width / tile.as_points()).floor() as usize).max(1);
    let across = (width / cols as f32).max(1.0);
    Layout::flush_grid(v2(across, shape.height(across)), cols, vcx.group_starts())
}

/// Where the pointer is in a paint: its window position, and whether it is over the view.
#[derive(Clone, Copy)]
pub struct Pointer {
    pub at: V2,
    pub over: bool,
}

/// Makes `layout` the list's geometry for this paint of a view filling `area`: the scroll range, the item the
/// keyboard moved to brought into view, where the content starts, and the row or group head's action under the
/// pointer. Returns the frame the view paints its tiles in.
pub fn lay_out(vcx: &mut ViewMut<'_>, area: Rect, layout: Layout, pointer: Pointer) -> Frame {
    let core = &mut *vcx.core;
    let n = core.shown().view().len();
    core.viewport_mut().scroll_mut().update(layout.content_size(n, area.size()), area.size());
    if let Some(item) = core.viewport_mut().scroll_mut().to_item.take()
        && let Some(row) = row_of(core.shown().view(), item)
    {
        core.viewport_mut().scroll_mut().show(layout.reveal_rect(row), 0.0);
    }
    let origin = area.min - core.viewport().scroll().offset;
    core.viewport_mut().set_origin(origin);
    core.viewport_mut().set_layout(layout.clone());
    core.viewport_mut().set_body(area);
    core.pointer_mut().pos = pointer.at;
    if core.pointer().band.is_none() {
        let on = pointer.over && area.contains(pointer.at) && !core.viewport().scroll().on_bar(pointer.at);
        core.pointer_mut().hovered = if on { core.viewport().grid_hit(pointer.at, n) } else { None };
        core.pointer_mut().group = if pointer.over { core.group_hit(pointer.at) } else { None };
    }
    let viewport = Rect::from_min_size(core.viewport().scroll().offset, area.size());
    Frame { layout, origin, viewport, clip: area, ground: core.palette().content }
}

/// What fills a tile: an image and its size in pixels.
#[derive(Clone, Copy)]
pub struct Picture<'a> {
    pub image: &'a Arc<RenderImage>,
    pub width: u32,
    pub height: u32,
}

impl<'a> Picture<'a> {
    /// The image of `icon`.
    pub fn of(icon: &'a Icon) -> Picture<'a> {
        Picture { image: &icon.image, width: icon.width, height: icon.height }
    }
}

/// An item and the tile it is shown in.
#[derive(Clone, Copy)]
pub struct ItemTile<'a> {
    pub rect: Rect,
    pub item: ItemIx,
    pub it: &'a FileItem,
    pub state: ItemState,
}

/// How a picture fills a tile of another shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureFit {
    /// It covers the tile, the rest is cropped.
    Cover,
    /// All of it shows, the tile's ground beside it.
    Whole,
}

impl PictureFit {
    /// How much a picture of `size` is scaled for a tile of `tile`.
    fn scale(self, size: V2, tile: V2) -> f32 {
        let (across, down) = (tile.x / size.x, tile.y / size.y);
        match self {
            PictureFit::Cover => across.max(down),
            PictureFit::Whole => across.min(down),
        }
    }
}

/// Paints `picture` into `tile` as `fit` says, at opacity `fade`. The caller clips to the tile.
pub fn picture(pt: &mut Painter, tile: Rect, picture: Picture<'_>, fit: PictureFit, fade: f32) {
    let size = v2(picture.width.max(1) as f32, picture.height.max(1) as f32);
    let scale = fit.scale(size, tile.size());
    pt.faded(fade, |pt| pt.image(Rect::from_center_size(tile.center(), size * scale), picture.image));
}

/// Paints the tile of a file shown as a picture, `thumbnail` being its picture as `fit` says: until it is there the
/// plain tile stands in if it takes long, and makes way for it as it fades in. Both are held back while the list
/// gathers its icons.
pub fn thumbnail_tile(
    vcx: &ViewMut<'_>,
    pt: &mut Painter,
    ic: &mut IconCtx,
    tile: ItemTile<'_>,
    thumbnail: &Thumbnail,
    fit: PictureFit,
) {
    let Thumbnail::Here(icon) = thumbnail else {
        let visible = ic.stand_in(thumbnail);
        return pt.faded(visible, |pt| plain_tile(vcx, pt, ic, tile));
    };
    let under = ic.under(icon.arrived);
    if under > 0.0 {
        pt.faded(under, |pt| plain_tile(vcx, pt, ic, tile));
    }
    let visible = ic.arriving(icon.arrived);
    picture(pt, tile.rect, Picture::of(icon), fit, visible * vcx.fade(tile.item, tile.it));
    pt.faded(visible, |pt| picture_marks(vcx, pt, tile.rect, tile.item));
}

/// The thumbnail of `item` with its longer side `px` pixels, if it is a file on this computer whose content is here
/// and its thumbnail is made (else it is asked for and the list repaints when it arrives).
pub fn thumbnail(vcx: &ViewMut<'_>, ic: &mut IconCtx, item: ItemIx, it: &FileItem, px: u32) -> Thumbnail {
    let read = vcx.read();
    let local = read.local_item(item).filter(|_| !it.is_cloud_only());
    let Some((local, generation)) = local.zip(vcx.core.content().icon_id()) else { return Thumbnail::Unasked };
    ic.icons.thumbnail(local, ThumbStamp::of(it), px, generation)
}

/// Paints the plain tile of a folder or a file without a picture: the item's icon above its name, both centered,
/// on the dark tile, with a hairline around it and a light veil while hovered.
pub fn plain_tile(vcx: &ViewMut<'_>, pt: &mut Painter, ic: &mut IconCtx, tile: ItemTile<'_>) {
    let ItemTile { rect: tile, item, it, state: st } = tile;
    pt.stroke(tile, 0.0, 1.0, TILE_EDGE);
    if st.hovered {
        pt.rect(tile, 0.0, faded(WHITE, 0.06));
    }
    let icon = if tile.height() >= PLAIN_ICON_FROM { PLAIN_ICON } else { PLAIN_ICON_SMALL };
    let line_h = pt.line_height(Size::Body);
    let top = tile.center().y - (icon + PLAIN_NAME_GAP + line_h) / 2.0;
    let icon_rect = Rect::from_min_size(v2(tile.center().x - icon / 2.0, top), v2(icon, icon));
    crate::paint::icon(&vcx.read(), pt, ic, icon_rect, item, icon, TILE);
    let room = (tile.width() - 2.0 * m::CELL_PAD).max(0.0);
    let (line, _) = pt.name_line(vcx.display_name(item), faded(PLAIN_TEXT, vcx.fade(item, it)), room);
    let width = f32::from(line.width());
    pt.line(&line, tile.center().x - width / 2.0, icon_rect.bottom() + PLAIN_NAME_GAP + line_h / 2.0, Size::Body);
    tag_dots(vcx, pt, tile, item);
}

/// How far a tile's marks stand in from its corners.
const MARK_PAD: f32 = 6.0;
/// The outer radius of a favorite's star on a picture.
const MARK_STAR: f32 = 8.0;
/// What sets a mark off from the picture below it.
const MARK_RING: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.55 };

/// Paints the marks of `item` on its tile's picture: a favorite's star in the upper left corner, the dots of its
/// tags in the upper right one. A plain tile needs no call: its icon carries the star and it paints its dots itself.
pub fn picture_marks(vcx: &ViewMut<'_>, pt: &mut Painter, tile: Rect, item: ItemIx) {
    if vcx.is_favorite(item) {
        let center = tile.min + v2(MARK_PAD + MARK_STAR, MARK_PAD + MARK_STAR);
        crate::marks::favorite_star(pt, center, MARK_STAR, MARK_RING);
    }
    tag_dots(vcx, pt, tile, item);
}

/// The dots of the tags of `item` in the upper right corner of its tile.
fn tag_dots(vcx: &ViewMut<'_>, pt: &mut Painter, tile: Rect, item: ItemIx) {
    let tags = vcx.tag_set(item);
    if tags.is_empty() {
        return;
    }
    let left = tile.right() - MARK_PAD - crate::marks::dots_width(tags);
    let cy = tile.top() + MARK_PAD + m::TAG_DOT / 2.0;
    crate::marks::paint_dots(pt, left, cy, tags, vcx.status().tag_colors, MARK_RING);
}

/// Where the name of `item` is edited: along the lower edge of its tile, where the hovered tile shows its name.
pub fn rename_field(vcx: &ViewRead<'_>, item: ItemIx) -> RenameAt {
    let Some(row) = row_of(vcx.core.shown().view(), item) else { return RenameAt::Hidden };
    let viewport = vcx.core.viewport();
    let tile = viewport.layout().item_rect(row).translate(viewport.origin());
    let height = m::LIST_ROW_HEIGHT - 4.0;
    let field = Rect::from_min_max(
        v2(tile.left() + m::CELL_PAD, tile.bottom() - m::CELL_PAD - height),
        v2(tile.right() - m::CELL_PAD, tile.bottom() - m::CELL_PAD),
    );
    RenameAt::At(field)
}

/// How a tile's states mark it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marks {
    /// A tint over the whole tile and a frame around it.
    Tinted,
    /// The frame alone: the tile plays, its picture keeps its colors.
    FrameOnly,
}

/// Paints what a tile's state adds over its picture: the selection's tint and frame (gray in the unfocused half of
/// a split view), the keyboard's ring, a drop's frame, and a light veil while pressed.
pub fn state_marks(pt: &mut Painter, tile: Rect, st: ItemState, p: &Palette, marks: Marks) {
    let marked = st.selected || st.drop_target;
    let color = if st.inactive && !st.drop_target { p.text_secondary } else { p.accent };
    let tinted = marks == Marks::Tinted;
    if marked {
        if tinted {
            pt.rect(tile, 0.0, faded(color, if st.pressed { 0.42 } else { 0.32 }));
        }
        pt.stroke(tile, 0.0, SELECTED_FRAME, color);
    } else if st.pressed && tinted {
        pt.rect(tile, 0.0, faded(WHITE, 0.08));
    }
    if st.focused {
        let ring = tile.shrink2(v2(SELECTED_FRAME, SELECTED_FRAME));
        pt.stroke(ring, 0.0, 1.0, WHITE);
    }
}

/// Paints the line of text over the lower edge of a hovered tile: a dark fade with `name` on the left (shortened
/// to fit) and `facts` on the right (left out where the tile is too narrow for both).
pub fn hover_row(pt: &mut Painter, tile: Rect, name: &str, facts: &str) {
    let line_h = pt.line_height(Size::Body);
    let height = (line_h * HOVER_ROW_LINES).min(tile.height());
    let band = Rect::from_min_max(v2(tile.left(), tile.bottom() - height), tile.max);
    pt.gradient(band, 180.0, faded(BLACK, 0.0), faded(BLACK, HOVER_ROW_SHADE));
    let y = tile.bottom() - m::CELL_PAD - line_h / 2.0;
    let room = (tile.width() - 2.0 * m::CELL_PAD).max(0.0);
    let facts_line = (!facts.is_empty()).then(|| pt.shape(facts, Size::Small, faded(WHITE, 0.8)));
    let facts_w = facts_line.as_ref().map_or(0.0, |l| f32::from(l.width()));
    // The facts stay whole; the name takes what is left, and all of it where that would be too little to read.
    let facts_fit = facts_w > 0.0 && room - facts_w - m::ICON_GAP >= NAME_MIN;
    let name_room = if facts_fit { room - facts_w - m::ICON_GAP } else { room };
    let (line, _) = pt.name_line(name, WHITE, name_room);
    pt.clipped(tile, |pt| {
        pt.line(&line, tile.left() + m::CELL_PAD, y, Size::Body);
        if let Some(facts_line) = facts_line.filter(|_| facts_fit) {
            pt.line(&facts_line, tile.right() - m::CELL_PAD - facts_w, y, Size::Small);
        }
    });
}

/// Paints the thin line along the lower edge of a tile that shows a place in what the tile plays: dim over the
/// tile's whole width, bright from the left up to `fraction` of it (0 the start, 1 the end).
pub fn progress_line(pt: &mut Painter, tile: Rect, fraction: f32) {
    let track = Rect::from_min_max(v2(tile.left(), tile.bottom() - PROGRESS_LINE), tile.max);
    pt.rect(track, 0.0, faded(WHITE, 0.25));
    let reached = track.left() + track.width() * fraction.clamp(0.0, 1.0);
    pt.rect(Rect::from_min_max(track.min, v2(reached, track.bottom())), 0.0, WHITE);
}

/// The place a click at `p` on the progress line of `tile` means, from 0 (the start) to 1 (the end); `None` for a
/// click elsewhere. The line takes clicks a little above itself too, thin as it is.
pub fn progress_hit(tile: Rect, p: V2) -> Option<f32> {
    let reach = Rect::from_min_max(v2(tile.left(), tile.bottom() - PROGRESS_REACH), tile.max);
    (reach.contains(p) && tile.width() > 0.0).then(|| ((p.x - tile.left()) / tile.width()).clamp(0.0, 1.0))
}

/// What a click on a tile's round button does, which is the sign it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonSign {
    /// Plays what the tile holds, or lets it go on.
    Play,
    /// Holds what plays in the tile.
    Pause,
}

/// The middle and the radius of the round button of `tile`.
fn button(tile: Rect) -> (V2, f32) {
    (tile.center(), (tile.width() * BUTTON_PART).clamp(BUTTON_LEAST, BUTTON_MOST))
}

/// Whether window point `p` is on the round button of `tile`.
pub fn button_hit(tile: Rect, p: V2) -> bool {
    let (center, radius) = button(tile);
    let (dx, dy) = (p.x - center.x, p.y - center.y);
    dx * dx + dy * dy <= radius * radius
}

/// Paints the round button in the middle of `tile` with `sign`: a triangle to play, two bars to pause.
pub fn play_button(pt: &mut Painter, tile: Rect, sign: ButtonSign) {
    let (center, radius) = button(tile);
    pt.circle_filled(center, radius, BUTTON_DISC);
    let half = radius * 0.42;
    match sign {
        ButtonSign::Play => {
            // Shifted a little to the right, where a triangle's weight lies.
            let left = center.x - half * 0.7;
            let points = [v2(left, center.y - half), v2(left + half * 1.8, center.y), v2(left, center.y + half)];
            pt.polygon(&points, WHITE);
        }
        ButtonSign::Pause => {
            let bar = v2(half * 0.6, half * 2.0);
            pt.rect(Rect::from_center_size(center - v2(half * 0.55, 0.0), bar), 0.0, WHITE);
            pt.rect(Rect::from_center_size(center + v2(half * 0.55, 0.0), bar), 0.0, WHITE);
        }
    }
}

/// A decoded picture as the window paints it: `bgra` is `width` × `height` pixels, rows top to bottom. `None`
/// when the bytes are not exactly that picture.
pub fn bgra_image(width: u32, height: u32, bgra: Vec<u8>) -> Option<Arc<RenderImage>> {
    // The container is named for RGBA, the window reads its bytes as BGRA.
    let buffer = image::RgbaImage::from_raw(width, height, bgra)?;
    Some(Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(buffer)])))
}

/// A tile without a picture, and what lies under a picture that does not cover its tile: as dark as a cinema's
/// wall in both themes, so the pictures stand out and a plain tile's icon and name read the same everywhere.
pub const TILE: Rgba = Rgba { r: 0.086, g: 0.086, b: 0.098, a: 1.0 };
/// The hairline that sets two plain tiles apart.
const TILE_EDGE: Rgba = Rgba { r: 0.16, g: 0.16, b: 0.18, a: 1.0 };
/// A plain tile's name.
const PLAIN_TEXT: Rgba = Rgba { r: 0.86, g: 0.86, b: 0.88, a: 1.0 };
/// A plain tile's icon in points, the smaller one of tiles too low for it, and the tile height from which the
/// larger one is used.
const PLAIN_ICON: f32 = 48.0;
const PLAIN_ICON_SMALL: f32 = 32.0;
const PLAIN_ICON_FROM: f32 = 130.0;
/// The room between a plain tile's icon and its name.
const PLAIN_NAME_GAP: f32 = 8.0;
const WHITE: Rgba = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
const BLACK: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
/// Width of the frame around a selected tile.
const SELECTED_FRAME: f32 = 2.0;
/// Height of the hover row's fade in lines of text.
const HOVER_ROW_LINES: f32 = 3.0;
/// How dark the hover row's fade is at the tile's lower edge.
const HOVER_ROW_SHADE: f32 = 0.78;
/// Height of the progress line.
const PROGRESS_LINE: f32 = 3.0;
/// How far above the tile's lower edge a click still means the progress line.
const PROGRESS_REACH: f32 = 14.0;
/// The least room the name keeps beside the facts.
const NAME_MIN: f32 = 80.0;
/// The round button in a tile's middle: its radius as a part of the tile's width, the least and the most it is,
/// and the dark disc under its sign.
const BUTTON_PART: f32 = 0.16;
const BUTTON_LEAST: f32 = 13.0;
const BUTTON_MOST: f32 = 26.0;
const BUTTON_DISC: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.6 };

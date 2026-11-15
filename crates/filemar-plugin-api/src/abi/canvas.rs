//! Canvas surfaces (API 0.9): views, pages of the preview pane and panes of the navigation pane that the plugin
//! draws itself ([`super::SURFACE_CANVAS`], [`FmCanvasContent`]).
//!
//! The plugin hands filemar a display list ([`super::FmHostApi::canvas_present`]): items drawn in order, each an
//! element of its own type ([`FmCanvasItem::kind`]) – rectangles, lines, filled polygons, text, icons and images –
//! and items that change the items after them – a clip, a transform (pan and zoom), an opacity. filemar keeps the
//! newest list of every window and paints it as often as the window needs; nothing is painted while no new list
//! comes, so an animation is the plugin sending lists at its own pace (filemar paints only the newest). Pan and
//! zoom without a new list: [`super::FmHostApi::canvas_transform`] changes a transform of the shown list. Images
//! are handed over once ([`super::FmHostApi::canvas_image`]) and named by id; a plugin that renders with an engine
//! of its own (a GPU drawing offscreen, a software renderer) hands over the rendered image and shows it with one
//! image element of the canvas's size.
//!
//! 3D stays in the plugin: it projects its scene onto 2D polygons and sorts them by depth itself.
//!
//! Coordinates are logical pixels with (0, 0) at the canvas's top left corner (the size and scale come as
//! [`super::EVENT_CANVAS_SIZE`]); colors are [`FmColorRef`]s, so a list follows the theme.
//!
//! An item may carry a hit area ([`FmCanvasHit`]): the item's shape (a line's within a few pixels) answers for its
//! hit id in the pointer events, its tooltip shows when the pointer rests on it, and its target – the path of a
//! node ([`super::FmHostApi::node_path`]) or of a real file or folder – makes it an item of filemar's: a click
//! selects it (Ctrl adds, the selection comes as [`super::EVENT_SURFACE_SELECTION`] and filemar marks it), a double
//! click opens it as the list opens it, the context menu is the target's (the full menu of a real file or folder,
//! the menu of a node in its level).
//!
//! Lists, transforms and images are not checked against the theme or the canvas's size: what lies outside is cut
//! off. More than [`CANVAS_PAINT_MAX`] drawing elements in a list keep the frame time: the rest is not painted, and
//! the plugin's log says so.

use super::FmStr;
use std::ffi::c_void;

/// [`FmCanvasContent::flags`]: the pointer's moves come as [`super::EVENT_CANVAS_POINTER_MOVE`] while no button is
/// held too (hover); without it only while one is (drag).
pub const CANVAS_HOVER: u32 = 1 << 0;
/// All flags this API version knows.
pub const CANVAS_FLAGS_ALL: u32 = CANVAS_HOVER;

/// [`super::FmSurface::details`] of [`super::SURFACE_CANVAS`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCanvasContent {
    pub size: usize,
    /// `CANVAS_*` flags.
    pub flags: u32,
}

/// Most items of one display list (`INVALID_ARGUMENT` above).
pub const CANVAS_ITEMS_MAX: usize = 100_000;
/// Most points of all lines and polygons of one display list.
pub const CANVAS_POINTS_MAX: usize = 1_000_000;
/// Most drawing elements painted of one list (clips, transforms and opacities do not count): the rest is left out
/// so that a frame stays within its time.
pub const CANVAS_PAINT_MAX: usize = 20_000;
/// Most images of one canvas surface ([`super::FmHostApi::canvas_image`]; `INVALID_ARGUMENT` above).
pub const CANVAS_IMAGES_MAX: usize = 64;
/// Most colors of one display list's palette ([`FmDisplayList::colors`]).
pub const CANVAS_COLORS_MAX: usize = 4096;

/// A color of a display list: `COLOR_NONE`, a color of the theme (`COLOR_TEXT` … `COLOR_SUCCESS`), or
/// `COLOR_OWN + i` for the list's own color `colors[i]` ([`FmDisplayList::colors`]).
pub type FmColorRef = u32;
/// Nothing is drawn (no fill, no border).
pub const COLOR_NONE: FmColorRef = 0;
/// The theme's text color.
pub const COLOR_TEXT: FmColorRef = 1;
/// The theme's color of secondary text (captions, details).
pub const COLOR_TEXT_SECONDARY: FmColorRef = 2;
/// The theme's accent color.
pub const COLOR_ACCENT: FmColorRef = 3;
/// The background of selected items.
pub const COLOR_SELECTION: FmColorRef = 4;
/// The background of the content (the list's background).
pub const COLOR_BACKGROUND: FmColorRef = 5;
/// Lines between parts (dividers, borders).
pub const COLOR_DIVIDER: FmColorRef = 6;
pub const COLOR_ERROR: FmColorRef = 7;
pub const COLOR_WARNING: FmColorRef = 8;
pub const COLOR_SUCCESS: FmColorRef = 9;
/// The first of the list's own colors.
pub const COLOR_OWN: FmColorRef = 0x100;

/// One of a display list's own colors. An array element: walked by its `size`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCanvasColor {
    pub size: usize,
    /// `0xAARRGGBB`; alpha 0: the theme's text color.
    pub light: u32,
    /// `0xAARRGGBB` for dark themes; alpha 0: `light`.
    pub dark: u32,
}

/// What a canvas shows ([`super::FmHostApi::canvas_present`]), borrowed for the call.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmDisplayList {
    pub size: usize,
    /// `item_count` items walked by their `size`, drawn in this order (later items over earlier ones), at most
    /// [`CANVAS_ITEMS_MAX`].
    pub items: *const FmCanvasItem,
    pub item_count: usize,
    /// The list's own colors, named by `COLOR_OWN + index`; at most [`CANVAS_COLORS_MAX`].
    pub colors: *const FmCanvasColor,
    pub color_count: usize,
    /// Fills the canvas before the items; `COLOR_NONE`: the theme's background.
    pub background: FmColorRef,
}

/// [`FmCanvasItem::kind`]: an [`FmCanvasRect`].
pub const ITEM_RECT: u32 = 1;
/// An [`FmCanvasLine`].
pub const ITEM_LINE: u32 = 2;
/// An [`FmCanvasPolygon`].
pub const ITEM_POLYGON: u32 = 3;
/// An [`FmCanvasText`].
pub const ITEM_TEXT: u32 = 4;
/// An [`FmCanvasIcon`].
pub const ITEM_ICON: u32 = 5;
/// An [`FmCanvasImage`].
pub const ITEM_IMAGE: u32 = 6;
/// An [`FmCanvasClip`]: the items after it are cut to a rectangle.
pub const ITEM_CLIP: u32 = 7;
/// An [`FmCanvasTransform`]: the items after it are moved and scaled.
pub const ITEM_TRANSFORM: u32 = 8;
/// An [`FmCanvasOpacity`]: the items after it are drawn translucent.
pub const ITEM_OPACITY: u32 = 9;

/// One item of a display list. An array element: walked by its `size`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCanvasItem {
    pub size: usize,
    /// `ITEM_*`.
    pub kind: u32,
    /// The struct of the kind (`FmCanvasRect` for [`ITEM_RECT`], …), borrowed for the call.
    pub element: *const c_void,
    /// Null, or the item's hit area. A clip, a transform or an opacity has none.
    pub hit: *const FmCanvasHit,
}

/// The hit area of an item: the item's shape.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCanvasHit {
    pub size: usize,
    /// Reported in the pointer events over the item; 0: none.
    pub id: u64,
    /// The path of a node or of a real file or folder: the item is that item to filemar (selection, double click,
    /// context menu); empty: none.
    pub target: FmStr,
    /// Shown when the pointer rests on the item; empty: none.
    pub tooltip: FmStr,
}

/// A point. Points and rectangles never grow: an array of points is walked by `size_of::<FmPoint>()`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FmPoint {
    pub x: f32,
    pub y: f32,
}

/// A rectangle: its top left corner and its size (not negative).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FmRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// [`ITEM_RECT`]: a rectangle, filled and / or bordered.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCanvasRect {
    pub size: usize,
    pub rect: FmRect,
    /// The radius of its corners; 0: square.
    pub radius: f32,
    pub fill: FmColorRef,
    /// The border, drawn inside the rectangle; `border_width` 0: none.
    pub border: FmColorRef,
    pub border_width: f32,
}

/// [`ITEM_LINE`]: a line through two or more points.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCanvasLine {
    pub size: usize,
    /// `point_count` points, at least 2.
    pub points: *const FmPoint,
    pub point_count: usize,
    /// Above 0.
    pub width: f32,
    pub color: FmColorRef,
}

/// [`ITEM_POLYGON`]: a filled polygon (closed by itself), with or without a border.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCanvasPolygon {
    pub size: usize,
    /// `point_count` corners, at least 3.
    pub points: *const FmPoint,
    pub point_count: usize,
    pub fill: FmColorRef,
    /// `border_width` 0: none.
    pub border: FmColorRef,
    pub border_width: f32,
}

/// [`FmCanvasText::align`]: `at` is the left end of the text.
pub const TEXT_LEFT: u32 = 0;
/// `at` is the middle of the text.
pub const TEXT_CENTER: u32 = 1;
/// `at` is the right end of the text.
pub const TEXT_RIGHT: u32 = 2;
/// [`FmCanvasText::font`]: filemar's font.
pub const FONT_UI: u32 = 0;
/// filemar's monospace font (the terminal's and the text viewer's).
pub const FONT_MONO: u32 = 1;

/// [`ITEM_TEXT`]: one line of text.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCanvasText {
    pub size: usize,
    /// Where the text is anchored: the top of the line, its left end, middle or right end by `align`.
    pub at: FmPoint,
    /// One line (a line break ends it).
    pub text: FmStr,
    /// In logical pixels, above 0; 0: filemar's size of body text.
    pub font_size: f32,
    /// `TEXT_LEFT`, `TEXT_CENTER` or `TEXT_RIGHT`.
    pub align: u32,
    /// `FONT_UI` or `FONT_MONO`.
    pub font: u32,
    pub color: FmColorRef,
}

/// [`ITEM_ICON`]: one of the plugin's registered icons ([`super::FmIcon`]) or one of filemar's (`filemar:…`),
/// scaled into a rectangle.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCanvasIcon {
    pub size: usize,
    pub rect: FmRect,
    pub icon: FmStr,
}

/// [`ITEM_IMAGE`]: an image of the canvas ([`super::FmHostApi::canvas_image`]) scaled into a rectangle; one that is
/// not there (yet) is left out.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCanvasImage {
    pub size: usize,
    pub rect: FmRect,
    pub image: FmStr,
}

/// [`ITEM_CLIP`]: the next `count` items are cut to `rect` (within the clips around it).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCanvasClip {
    pub size: usize,
    pub rect: FmRect,
    /// How many items after this one it covers, items inside nested clips, transforms and opacities included; at
    /// most as many as follow.
    pub count: u32,
}

/// [`ITEM_TRANSFORM`]: the next `count` items are scaled by `scale` and moved by (`dx`, `dy`): a point (x, y) of
/// them is drawn at (x · scale + dx, y · scale + dy) – within the transforms around it. Text and line widths are
/// scaled too.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCanvasTransform {
    pub size: usize,
    /// Names it for [`super::FmHostApi::canvas_transform`]; empty: none.
    pub id: FmStr,
    pub dx: f32,
    pub dy: f32,
    /// Above 0.
    pub scale: f32,
    /// As [`FmCanvasClip::count`].
    pub count: u32,
}

/// [`ITEM_OPACITY`]: the next `count` items are drawn with `opacity` (within the opacities around it).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCanvasOpacity {
    pub size: usize,
    /// 0 (invisible) to 1 (opaque).
    pub opacity: f32,
    /// As [`FmCanvasClip::count`].
    pub count: u32,
}

//! Sizes and colors of the library view (`list/library`): a bookcase of wooden shelves on a darker back wall,
//! books in the hues of their file class (as in the landscape), a little lighter or darker from book to book so
//! neighbors stand apart, folders as boxes in Explorer's folder yellow or their folder color, brass name plates.

use super::scape::class_color;
use super::{Palette, mix};
use filemar_core::library::Volume;
use filemar_core::scape::class::FileClass;
use gpui::{Rgba, hsla};

/// Space around the bookcase, and a shelf's height (books, the room above them and the board below).
pub const MARGIN: f32 = 10.0;
pub const SHELF_H: f32 = 128.0;
/// The board's thickness, the room above the tallest book, and the gap between two volumes.
pub const BOARD: f32 = 10.0;
pub const HEADROOM: f32 = 14.0;
pub const GAP: f32 = 1.0;
/// The name plates' column left of the books, the plate's height and the space around it.
pub const PLATE_W: f32 = 156.0;
pub const PLATE_H: f32 = 42.0;
pub const PLATE_PAD: f32 = 10.0;
/// A spine's thickness, thinnest and thickest (the file's size on a logarithmic scale).
pub const SPINE_MIN: f32 = 6.0;
pub const SPINE_MAX: f32 = 40.0;
/// A spine shows its name from this thickness on; the room kept free at its ends.
pub const SPINE_TEXT_MIN: f32 = 14.0;
pub const SPINE_TEXT_PAD: f32 = 8.0;
/// The bands across a spine: how far from its ends, how thick (a share of its height, at least the least), and a
/// carton's tape.
pub const BAND_AT: f32 = 0.1;
pub const BAND_SHARE: f32 = 0.04;
pub const BAND_MIN: f32 = 2.0;
pub const TAPE: f32 = 6.0;
/// A box's lid (a share of its height), its label card's height and the room beside the card and its text.
pub const LID_SHARE: f32 = 0.16;
pub const CARD_H: f32 = 22.0;
pub const CARD_INSET: f32 = 5.0;
/// Where a plain e-book cover's title stands (a share of its height from the top).
pub const COVER_TITLE: f32 = 0.25;
/// A carton's least width and how much wider it is than the file's spine would be.
pub const CARTON_MIN: f32 = 26.0;
pub const CARTON_WIDEN: f32 = 1.6;
/// A face-out e-book's width, a folder's box width, and the "+N more" end piece's width.
pub const EBOOK_W: f32 = 62.0;
pub const BOX_W: f32 = 66.0;
pub const MORE_W: f32 = 56.0;
/// How many book outlines a shelf that is still being read shows, and their thicknesses in turn.
pub const PLACEHOLDER: [f32; 12] = [14.0, 9.0, 22.0, 12.0, 18.0, 8.0, 26.0, 11.0, 16.0, 20.0, 10.0, 15.0];
/// Corner radius of a volume and of a plate.
pub const RADIUS: f32 = 2.0;
/// Width of the selection's and the keyboard focus's outline.
pub const OUTLINE: f32 = 2.0;
/// Pixels a wheel notch scrolls the bookcase.
pub const WHEEL_STEP: f32 = 64.0;
/// Space between a plate's edge and its text, and the least width of the rename field.
pub const TEXT_PAD: f32 = 8.0;
pub const RENAME_MIN: f32 = 200.0;
/// Shelves read at once, and shelves kept read at most (the ones seen longest ago go first).
pub const READERS: usize = 4;
pub const KEPT: usize = 400;

/// A volume's height as a share of the tallest one's; paperbacks and tall volumes are a little taller or shorter
/// by `shade` (0..1, from the name), so a row of them is not flat on top.
pub fn height(volume: Volume, shade: f32) -> f32 {
    let vary = 0.92 + 0.08 * shade;
    match volume {
        Volume::Paperback => 0.72 * vary,
        Volume::Tall => 0.96 * vary,
        Volume::Carton => 0.56,
        Volume::Ebook => 0.84,
        Volume::Box => 0.62,
    }
}

/// A volume's width on the shelf: a book's spine by its file's size, a carton wider, e-books and boxes fixed.
pub fn width(volume: Volume, size: u64) -> f32 {
    let spine = filemar_core::library::spine(size, SPINE_MIN, SPINE_MAX);
    match volume {
        Volume::Paperback | Volume::Tall => spine,
        Volume::Carton => (spine * CARTON_WIDEN).max(CARTON_MIN),
        Volume::Ebook => EBOOK_W,
        Volume::Box => BOX_W,
    }
}

pub struct LibraryColors {
    /// The back wall, a board, its lit front edge, a board under a drag.
    pub wall: Rgba,
    pub board: Rgba,
    pub board_edge: Rgba,
    pub drop: Rgba,
    pub plate: Rgba,
    pub plate_text: Rgba,
    pub plate_dim: Rgba,
    pub folder: Rgba,
    /// The outlines of a shelf being read, the end piece.
    pub outline: Rgba,
    pub more: Rgba,
    pub selected: Rgba,
    pub hover: Rgba,
    pub focus_ring: Rgba,
    pub text: Rgba,
    pub text_dim: Rgba,
    dark: bool,
}

impl LibraryColors {
    pub fn new(p: &Palette) -> LibraryColors {
        let white = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
        let wood = Rgba::from(hsla(0.075, 0.38, if p.dark { 0.3 } else { 0.56 }, 1.0));
        let brass = Rgba::from(hsla(0.12, 0.5, if p.dark { 0.52 } else { 0.66 }, 1.0));
        LibraryColors {
            wall: mix(p.content, wood, if p.dark { 0.18 } else { 0.12 }),
            board: wood,
            board_edge: mix(wood, white, 0.22),
            drop: Rgba { a: 0.22, ..p.accent },
            plate: brass,
            plate_text: Rgba { r: 0.14, g: 0.11, b: 0.06, a: 1.0 },
            plate_dim: Rgba { r: 0.3, g: 0.25, b: 0.15, a: 1.0 },
            folder: Rgba::from(hsla(0.115, 0.72, if p.dark { 0.5 } else { 0.62 }, 1.0)),
            outline: mix(p.content, p.text, 0.22),
            more: mix(wood, p.content, 0.35),
            selected: if p.dark { mix(p.accent, white, 0.25) } else { p.accent },
            hover: if p.dark { Rgba { a: 0.16, ..white } } else { Rgba { a: 0.3, ..white } },
            focus_ring: p.text,
            text: p.text,
            text_dim: p.text_secondary,
            dark: p.dark,
        }
    }

    /// A book of `class`, a little lighter or darker by `shade` (0..1, from its name) than its neighbors.
    pub fn book(&self, class: FileClass, shade: f32) -> Rgba {
        let base = class_color(class, self.dark);
        let t = (shade - 0.5) * 0.36;
        if t >= 0.0 {
            mix(base, Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, t)
        } else {
            mix(base, Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }, -t)
        }
    }

    /// The bands at a spine's top and bottom.
    pub fn band(&self, fill: Rgba) -> Rgba {
        mix(fill, Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }, 0.25)
    }

    /// A box's label card on `fill`.
    pub fn card(&self, fill: Rgba) -> Rgba {
        mix(fill, Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, 0.7)
    }

    /// Text that reads on `fill`.
    pub fn text_on(&self, fill: Rgba) -> Rgba {
        let light = 0.299 * fill.r + 0.587 * fill.g + 0.114 * fill.b;
        if light > 0.55 { Rgba { r: 0.1, g: 0.1, b: 0.1, a: 1.0 } } else { Rgba { r: 0.97, g: 0.97, b: 0.97, a: 1.0 } }
    }
}

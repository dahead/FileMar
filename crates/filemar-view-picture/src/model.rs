//! The picture view's model (mode `"Pictures"`): the shape of the tiles ([`TileForm`]), the widths they zoom through
//! ([`TILE_SIZES`]), what the view keeps in its section of the settings ([`PicturePrefs`]), which items are pictures
//! ([`is_picture`]), the thumbnails asked for ([`thumb_px`]) and a picture's size as text ([`size_text`]).

use filemar_fs::listing::FileType;
use filemar_fs::tree::FileClass;
use filemar_fs::usage::Dimensions;
use filemar_i18n::{Choice, tr_mark};
use filemar_view::media_tiles::{PictureFit, TileSizes, TileWidth};
use serde::{Deserialize, Serialize};

/// The shape of the tiles, and how a picture fills its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum TileForm {
    /// Squares, the pictures cropped to them.
    #[default]
    Cropped,
    /// Squares, each with its whole picture.
    Whole,
    /// Each tile in its picture's shape, in lines of one height.
    OwnShape,
}

impl TileForm {
    /// How a picture fills its tile. In its own shape it covers it: the two differ by rounding at most.
    pub(crate) fn fit(self) -> PictureFit {
        match self {
            TileForm::Cropped | TileForm::OwnShape => PictureFit::Cover,
            TileForm::Whole => PictureFit::Whole,
        }
    }
}

impl Choice for TileForm {
    const ALL: &'static [TileForm] = &[TileForm::Cropped, TileForm::Whole, TileForm::OwnShape];

    fn label(self) -> &'static str {
        match self {
            TileForm::Cropped => tr_mark!("picture.cropped"),
            TileForm::Whole => tr_mark!("picture.whole"),
            TileForm::OwnShape => tr_mark!("picture.own_shape"),
        }
    }
}

/// The tile widths of the picture view, one zoom step apart.
pub(crate) const TILE_SIZES: TileSizes = TileSizes::new(&[
    TileWidth::points(100),
    TileWidth::points(130),
    TileWidth::points(160),
    TileWidth::points(200),
    TileWidth::points(240),
    TileWidth::points(320),
    TileWidth::points(400),
    TileWidth::points(480),
    TileWidth::points(640),
    TileWidth::points(800),
    TileWidth::points(960),
]);

/// The height of a line of tiles in their own shapes as a part of the tile width: a common photo is then a little
/// wider than that, an upright one narrower.
const LINE_HEIGHT: f32 = 0.75;

/// The height the lines of tiles in their own shapes are chosen near to, for tiles of `width`.
pub(crate) fn line_height(width: TileWidth) -> f32 {
    width.as_points() * LINE_HEIGHT
}

/// The longer side of the thumbnails in pixels: one size for the common zoom steps, so zooming between them asks for
/// none again, and a larger one for tiles it would be blurred in.
const THUMB_PX: u32 = 512;
const LARGE_THUMB_PX: u32 = 1024;

/// The size of the thumbnails for tiles of `width` on a screen with `scale` pixels per point.
pub(crate) fn thumb_px(width: TileWidth, scale: f32) -> u32 {
    if width.as_points() * scale <= THUMB_PX as f32 { THUMB_PX } else { LARGE_THUMB_PX }
}

/// The picture view's section of the settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct PicturePrefs {
    /// The tile width chosen by zooming.
    tile: TileWidth,
    pub(crate) form: TileForm,
}

impl Default for PicturePrefs {
    fn default() -> Self {
        PicturePrefs { tile: TileWidth::points(240), form: TileForm::default() }
    }
}

impl PicturePrefs {
    /// The tile width, within the view's zoom steps (a file another version wrote may hold any width).
    pub(crate) fn tile(&self) -> TileWidth {
        TILE_SIZES.clamp(self.tile)
    }

    pub(crate) fn set_tile(&mut self, tile: TileWidth) {
        self.tile = TILE_SIZES.clamp(tile);
    }
}

/// Whether an item of type `ty` is a picture, whose tile its thumbnail fills.
pub(crate) fn is_picture(ty: &FileType) -> bool {
    match ty {
        FileType::Folder => false,
        FileType::File(ext) => FileClass::of(ext.as_ref()) == FileClass::Image,
    }
}

/// A picture's size as its hovered tile shows it: "4000×3000".
pub(crate) fn size_text(size: Dimensions) -> String {
    format!("{}×{}", size.width, size.height)
}

//! The video view's model (mode `"Videos"`): what a tile shows ([`Tile`]), the widths the tiles zoom through
//! ([`TILE_SIZES`]) and what the view keeps in its section of the settings ([`VideoPrefs`]).

use filemar_fs::listing::FileType;
use filemar_fs::tree::FileClass;
use filemar_view::media_tiles::{TileSizes, TileWidth};
use serde::{Deserialize, Serialize};

/// What the tile of an item shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tile {
    /// A video: its picture fills the tile.
    Video,
    /// A folder or any other file: a plain tile with icon and name.
    Plain,
}

impl Tile {
    /// The tile of an item of type `ty`.
    pub(crate) fn of(ty: &FileType) -> Tile {
        match ty {
            FileType::Folder => Tile::Plain,
            FileType::File(ext) => match FileClass::of(ext.as_ref()) {
                FileClass::Video => Tile::Video,
                FileClass::Code
                | FileClass::Document
                | FileClass::Image
                | FileClass::Audio
                | FileClass::Archive
                | FileClass::Binary
                | FileClass::Other => Tile::Plain,
            },
        }
    }
}

/// The tile widths of the video view, one zoom step apart.
pub(crate) const TILE_SIZES: TileSizes = TileSizes::new(&[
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

/// The video view's section of the settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct VideoPrefs {
    /// The tile width chosen by zooming.
    tile: TileWidth,
}

impl Default for VideoPrefs {
    fn default() -> Self {
        VideoPrefs { tile: TileWidth::points(320) }
    }
}

impl VideoPrefs {
    /// The tile width, within the view's zoom steps (a file another version wrote may hold any width).
    pub(crate) fn tile(&self) -> TileWidth {
        TILE_SIZES.clamp(self.tile)
    }

    pub(crate) fn set_tile(&mut self, tile: TileWidth) {
        self.tile = TILE_SIZES.clamp(tile);
    }
}

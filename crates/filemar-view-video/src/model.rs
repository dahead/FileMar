//! The video view's model (mode `"Videos"`): what a tile shows ([`Tile`]), the widths the tiles zoom through
//! ([`TILE_SIZES`]), what the view keeps in its section of the settings ([`VideoPrefs`], [`DecoderChoice`]), what a
//! video is known by ([`VideoKey`]), the stills of its hover preview ([`STILLS`], [`still_size`]), the size of the
//! frames it plays with ([`frame_size`]) and its facts as text ([`facts_text`]).

use filemar_fs::listing::FileType;
use filemar_fs::path::LocalPath;
use filemar_fs::tree::FileClass;
use filemar_view::media_tiles::{TileSizes, TileWidth};
use filemar_view::view_host::{FrameSize, StillCount, ThumbStamp, VideoDecoder, VideoFacts};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// What the tile of an item shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tile {
    /// A video: its picture fills the tile.
    Video,
    /// A picture: it fills the tile, without preview or playing.
    Picture,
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
                FileClass::Image => Tile::Picture,
                FileClass::Code
                | FileClass::Document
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

/// The decoder the user chose in the settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum DecoderChoice {
    /// The one the system prefers.
    #[default]
    Automatic,
    Ffmpeg,
    MediaFoundation,
}

impl DecoderChoice {
    /// The choice of exactly `decoder`.
    pub(crate) fn of(decoder: VideoDecoder) -> DecoderChoice {
        match decoder {
            VideoDecoder::Ffmpeg => DecoderChoice::Ffmpeg,
            VideoDecoder::MediaFoundation => DecoderChoice::MediaFoundation,
        }
    }

    /// The decoder to use among those the system offers (`offered`, the preferred one first): the chosen one,
    /// or the preferred one when none is chosen or the chosen one is not there.
    pub(crate) fn pick(self, offered: &[VideoDecoder]) -> Option<VideoDecoder> {
        offered.iter().copied().find(|&decoder| DecoderChoice::of(decoder) == self).or(offered.first().copied())
    }
}

/// The video view's section of the settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct VideoPrefs {
    /// The tile width chosen by zooming.
    tile: TileWidth,
    /// Whether a tile the pointer rests on shows stills of its video.
    pub(crate) preview: bool,
    /// Whether the videos' tiles have the button that plays them there.
    pub(crate) play: bool,
    pub(crate) decoder: DecoderChoice,
}

impl Default for VideoPrefs {
    fn default() -> Self {
        VideoPrefs { tile: TileWidth::points(320), preview: true, play: true, decoder: DecoderChoice::Automatic }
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

/// What a video is known by: its path and what the file was like, so a file that changed is another video.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct VideoKey {
    pub(crate) path: LocalPath,
    pub(crate) stamp: ThumbStamp,
}

/// The stills of a hover preview.
pub(crate) const STILLS: StillCount = match StillCount::new(10) {
    Some(count) => count,
    None => panic!("ten stills are at least one"),
};

/// The longer side of a still in pixels.
const STILL_PX: u32 = 384;

/// The size of the stills of a video whose picture is `video`: the same shape, the longer side [`STILL_PX`] (the
/// video's own size where it is smaller), both sides even as decoders want them.
pub(crate) fn still_size(video: FrameSize) -> FrameSize {
    let long = video.width().max(video.height());
    let scale = (f64::from(STILL_PX) / f64::from(long)).min(1.0);
    let side = |pixels: u32| ((f64::from(pixels) * scale / 2.0).round() as u32 * 2).max(2);
    FrameSize::new(side(video.width()), side(video.height())).unwrap_or(video)
}

/// The size of the frames a video whose picture is `video` plays with in a tile of `tile` pixels: the video's
/// shape, large enough to cover the tile (the video's own size where that is smaller), both sides even as decoders
/// want them.
pub(crate) fn frame_size(video: FrameSize, tile: FrameSize) -> FrameSize {
    let across = f64::from(tile.width()) / f64::from(video.width());
    let down = f64::from(tile.height()) / f64::from(video.height());
    let scale = across.max(down).min(1.0);
    let side = |pixels: u32| ((f64::from(pixels) * scale / 2.0).round() as u32 * 2).max(2);
    FrameSize::new(side(video.width()), side(video.height())).unwrap_or(video)
}

/// A video's length and picture size as a hovered tile shows them: "1:07:52 · 3840×2160".
pub(crate) fn facts_text(facts: &VideoFacts) -> String {
    format!("{} · {}×{}", clock_text(facts.duration), facts.size.width(), facts.size.height())
}

/// A length as a player shows it: "0:42", "12:34", "1:07:52".
fn clock_text(length: Duration) -> String {
    let secs = length.as_secs();
    let (hours, minutes, seconds) = (secs / 3600, (secs % 3600) / 60, secs % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

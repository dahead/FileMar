//! The audio view's model (mode `"Music"`): what a tile shows ([`Tile`]), the widths the tiles zoom through
//! ([`TILE_SIZES`]), what the view keeps in its section of the settings ([`AudioPrefs`], with what is shown of
//! the playing track's sound, [`SoundPicture`]), what a track is known by ([`TrackKey`]) and what was read of it ([`TrackInfo`]), a cover picture's identity ([`CoverId`]) and which
//! file of a folder is its cover ([`FolderCover`]), the hue of a tile without a picture ([`Hue`]), the loudness
//! steps of the settings ([`VOLUMES`]) and a track's artist and length as text ([`facts_text`]).

use filemar_audio::Volume;
use filemar_audio::tags::TrackTags;
use filemar_fs::listing::FileType;
use filemar_fs::path::LocalPath;
use filemar_fs::tree::FileClass;
use filemar_i18n::{Choice, tr_mark};
use filemar_view::media_tiles::{TileSizes, TileWidth};
use filemar_view::view_host::ThumbStamp;
use serde::{Deserialize, Serialize};
use std::ffi::OsStr;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::time::Duration;

/// What the tile of an item shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tile {
    /// A track: its cover fills the tile.
    Track,
    /// A folder or any other file: a plain tile with icon and name.
    Plain,
}

impl Tile {
    /// The tile of an item of type `ty`.
    pub(crate) fn of(ty: &FileType) -> Tile {
        match ty {
            FileType::Folder => Tile::Plain,
            FileType::File(ext) => match FileClass::of(ext.as_ref()) {
                FileClass::Audio => Tile::Track,
                FileClass::Code
                | FileClass::Document
                | FileClass::Image
                | FileClass::Video
                | FileClass::Archive
                | FileClass::Binary
                | FileClass::Other => Tile::Plain,
            },
        }
    }
}

/// The tile widths of the audio view, one zoom step apart.
pub(crate) const TILE_SIZES: TileSizes = TileSizes::new(&[
    TileWidth::points(96),
    TileWidth::points(128),
    TileWidth::points(160),
    TileWidth::points(200),
    TileWidth::points(240),
    TileWidth::points(320),
    TileWidth::points(400),
    TileWidth::points(480),
]);

/// The loudness steps the settings offer, in percent.
pub(crate) const VOLUMES: [Volume; 10] = [
    Volume::percent(10),
    Volume::percent(20),
    Volume::percent(30),
    Volume::percent(40),
    Volume::percent(50),
    Volume::percent(60),
    Volume::percent(70),
    Volume::percent(80),
    Volume::percent(90),
    Volume::percent(100),
];

/// One step of the loudness through [`VOLUMES`], as a wheel notch over the button of the track in the player asks
/// for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VolumeStep {
    Louder,
    Quieter,
}

impl VolumeStep {
    /// The next step from `volume` in this direction, or `None` at the end of the steps. A loudness between two
    /// steps (a file another version wrote may hold any) goes to the step beside it.
    pub(crate) fn from(self, volume: Volume) -> Option<Volume> {
        match self {
            VolumeStep::Louder => VOLUMES.iter().copied().find(|v| *v > volume),
            VolumeStep::Quieter => VOLUMES.iter().copied().rev().find(|v| *v < volume),
        }
    }
}

/// GPUI reports a wheel notch as 3 lines.
const LINES_PER_NOTCH: f32 = 3.0;

/// The pixels of a touchpad's scrolling that count as one wheel notch.
const PIXELS_PER_NOTCH: f32 = 40.0;

/// How far the wheel turned, in notches (up is positive).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WheelTurn(f32);

impl WheelTurn {
    pub(crate) fn lines(lines: f32) -> WheelTurn {
        WheelTurn(lines / LINES_PER_NOTCH)
    }

    pub(crate) fn pixels(pixels: f32) -> WheelTurn {
        WheelTurn(pixels / PIXELS_PER_NOTCH)
    }
}

/// The wheel's turning over the button, collected until it makes a whole notch: a touchpad sends many small
/// turns, a wheel one notch at a time.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct VolumeWheel {
    /// The notches turned and not yet spent on a step.
    rest: f32,
}

impl VolumeWheel {
    /// Takes `turn`; a whole notch collected is the step returned. Turning back drops what was collected.
    pub(crate) fn turned(&mut self, turn: WheelTurn) -> Option<VolumeStep> {
        if self.rest * turn.0 < 0.0 {
            self.rest = 0.0;
        }
        self.rest += turn.0;
        if self.rest >= 1.0 {
            self.rest -= 1.0;
            Some(VolumeStep::Louder)
        } else if self.rest <= -1.0 {
            self.rest += 1.0;
            Some(VolumeStep::Quieter)
        } else {
            None
        }
    }
}

/// What the tile of the track in the player shows of its sound.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum SoundPicture {
    /// How loud the low to the high notes are just now, moving with the music.
    #[default]
    Spectrum,
    /// The loudness over the track's whole length.
    Waveform,
}

impl SoundPicture {
    pub(crate) fn flipped(self) -> SoundPicture {
        match self {
            SoundPicture::Spectrum => SoundPicture::Waveform,
            SoundPicture::Waveform => SoundPicture::Spectrum,
        }
    }
}

impl Choice for SoundPicture {
    const ALL: &'static [SoundPicture] = &[SoundPicture::Spectrum, SoundPicture::Waveform];

    fn label(self) -> &'static str {
        match self {
            SoundPicture::Spectrum => tr_mark!("audio.spectrum"),
            SoundPicture::Waveform => tr_mark!("audio.waveform"),
        }
    }
}

/// The audio view's section of the settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct AudioPrefs {
    /// The tile width chosen by zooming.
    tile: TileWidth,
    /// How loud the tracks play.
    pub(crate) volume: Volume,
    /// What the tile of the track in the player shows of its sound.
    pub(crate) picture: SoundPicture,
}

impl Default for AudioPrefs {
    fn default() -> Self {
        AudioPrefs { tile: TileWidth::points(200), volume: Volume::FULL, picture: SoundPicture::default() }
    }
}

impl AudioPrefs {
    /// The tile width, within the view's zoom steps (a file another version wrote may hold any width).
    pub(crate) fn tile(&self) -> TileWidth {
        TILE_SIZES.clamp(self.tile)
    }

    pub(crate) fn set_tile(&mut self, tile: TileWidth) {
        self.tile = TILE_SIZES.clamp(tile);
    }
}

/// What a track is known by: its path and what the file was like, so a file that changed is another track.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TrackKey {
    pub(crate) path: LocalPath,
    pub(crate) stamp: ThumbStamp,
}

/// Which picture a cover is: two tracks with the same picture (an album's) share one image.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct CoverId(u64);

impl CoverId {
    /// The picture a track's file holds, known by its bytes.
    pub(crate) fn embedded(bytes: &[u8]) -> CoverId {
        CoverId::hashed(0u8, bytes)
    }

    /// The picture file of a folder, known by its path, time and size.
    pub(crate) fn file(path: &Path, modified_nanos: u128, len: u64) -> CoverId {
        CoverId::hashed(1u8, (path, modified_nanos, len))
    }

    fn hashed(kind: u8, of: impl Hash) -> CoverId {
        // The id lives in this run only, so the standard hasher will do.
        let mut hasher = DefaultHasher::new();
        (kind, of).hash(&mut hasher);
        CoverId(hasher.finish())
    }
}

/// What was read of a track.
#[derive(Clone, Debug)]
pub(crate) struct TrackInfo {
    pub(crate) tags: TrackTags,
    /// Its cover picture; `None`: it has none, its tile is a drawn one.
    pub(crate) cover: Option<CoverId>,
}

/// A folder's picture file that is the cover of its tracks without one of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum FolderCover {
    /// `cover.jpg`: preferred where a folder has both.
    Cover,
    /// `folder.jpg`.
    Folder,
}

impl FolderCover {
    /// Which cover file `name` is, whatever its letters' case; `None` for any other file.
    pub(crate) fn of(name: &OsStr) -> Option<FolderCover> {
        let name = name.to_str()?;
        if name.eq_ignore_ascii_case("cover.jpg") {
            Some(FolderCover::Cover)
        } else if name.eq_ignore_ascii_case("folder.jpg") {
            Some(FolderCover::Folder)
        } else {
            None
        }
    }
}

/// The hue of a tile drawn in place of a cover, in degrees around the color wheel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Hue(f32);

impl Hue {
    /// The hue of the album named `album`: the same for every track of it, and in every run.
    pub(crate) fn of_album(album: &str) -> Hue {
        // FNV-1a: the standard hasher promises no value across versions, and an album keeps its color.
        let hash = album.bytes().fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| {
            (hash ^ u64::from(byte.to_ascii_lowercase())).wrapping_mul(0x0000_0100_0000_01b3)
        });
        Hue((hash % 360) as f32)
    }

    /// From 0 to 1 around the wheel.
    pub(crate) fn turn(self) -> f32 {
        self.0 / 360.0
    }
}

/// A track's artist and length as a hovered tile shows them: "Nina Simone · 3:42"; what is not known is left out.
pub(crate) fn facts_text(artist: Option<&str>, length: Option<Duration>) -> String {
    match (artist, length.map(clock_text)) {
        (Some(artist), Some(length)) => format!("{artist} · {length}"),
        (Some(artist), None) => artist.to_owned(),
        (None, Some(length)) => length,
        (None, None) => String::new(),
    }
}

/// A length as a player shows it: "0:42", "12:34", "1:07:52".
fn clock_text(length: Duration) -> String {
    let secs = length.as_secs();
    let (hours, minutes, seconds) = (secs / 3600, (secs % 3600) / 60, secs % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

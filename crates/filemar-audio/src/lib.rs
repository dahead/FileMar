//! filemar's sound, without UI and without platform code: the one player of the program ([`player`]: a file plays
//! from its start, pauses, jumps and stops; decoding and output are rodio's, on Windows and Linux alike), what a
//! track's file says about it ([`tags`]: title, artist, album, length and the cover picture kept in the file) and
//! its loudness over its length ([`waveform`], kept in a folder of the system's cache). What sounds just now is told
//! from the low to the high notes ([`spectrum`]). Short sounds that come from no
//! file are a [`sound`]. The values they share are
//! here: a place in a track ([`TrackPosition`]), the loudness of the output ([`Volume`]) and why a track cannot be
//! read or played ([`AudioError`]).

pub mod player;
pub mod sound;
pub mod spectrum;
pub mod tags;
pub mod waveform;

use serde::{Deserialize, Serialize};
use std::fmt;
use std::time::Duration;

/// A place in a track: the time from its start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct TrackPosition(Duration);

impl TrackPosition {
    /// The track's start.
    pub const START: TrackPosition = TrackPosition(Duration::ZERO);

    /// The place at `fraction` (0 the start, 1 the end) of a track `length` long.
    pub fn at_fraction(fraction: f32, length: Duration) -> TrackPosition {
        TrackPosition(length.mul_f64(f64::from(fraction.clamp(0.0, 1.0))))
    }

    pub fn from_start(self) -> Duration {
        self.0
    }

    /// How far through a track `length` long the place is, from 0 (the start) to 1 (the end).
    pub fn fraction_of(self, length: Duration) -> f32 {
        if length.is_zero() { 0.0 } else { (self.0.as_secs_f64() / length.as_secs_f64()).clamp(0.0, 1.0) as f32 }
    }

    /// The place `later` after this one, at most `end`.
    pub fn advanced(self, later: Duration, end: Option<Duration>) -> TrackPosition {
        let at = self.0.saturating_add(later);
        TrackPosition(end.map_or(at, |end| at.min(end)))
    }
}

/// How loud the player is, in percent of the track's own loudness.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Volume(u8);

impl Volume {
    pub const FULL: Volume = Volume(100);

    /// `percent` of the track's loudness, at most all of it.
    pub const fn percent(percent: u8) -> Volume {
        Volume(if percent > 100 { 100 } else { percent })
    }

    pub fn as_percent(self) -> u8 {
        self.0.min(100)
    }

    /// The factor the samples are multiplied with: the square of the fraction, as the ear hears half the
    /// amplitude as far more than half as loud.
    pub(crate) fn gain(self) -> f32 {
        let fraction = f32::from(self.as_percent()) / 100.0;
        fraction * fraction
    }
}

impl Default for Volume {
    fn default() -> Self {
        Volume::FULL
    }
}

/// Why a track cannot be read or played.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AudioError {
    /// The system has no device to play on.
    NoDevice,
    /// The file is no sound the decoders read.
    Unsupported,
    /// The file cannot be read; the system's words for why.
    Io(String),
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AudioError::NoDevice => f.write_str("no audio output device"),
            AudioError::Unsupported => f.write_str("unsupported audio format"),
            AudioError::Io(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for AudioError {}

impl From<std::io::Error> for AudioError {
    fn from(error: std::io::Error) -> Self {
        AudioError::Io(error.to_string())
    }
}

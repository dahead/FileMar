//! The tones of messages and marks that are not plain text: an error, a warning, a success. Each has one color
//! per palette brightness, readable on that palette's grounds.

use super::Palette;
use crate::color::{SIGNAL_RED, hex};
use gpui::Rgba;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Something failed or is invalid.
    Error,
    /// Something waits for a decision, or some items failed.
    Warning,
    /// Something checked out ("the hashes match", a valid signature).
    Success,
}

impl Tone {
    pub fn color(self, p: &Palette) -> Rgba {
        match self {
            Tone::Error => p.brightness.dark_or(hex(0xFF99A4), SIGNAL_RED),
            Tone::Warning => p.brightness.dark_or(hex(0xE8B44C), hex(0x9D5D00)),
            Tone::Success => hex(0x3CA05A),
        }
    }
}

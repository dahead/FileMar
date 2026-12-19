//! The tint that sets a zone apart from its neighbors, in turn from the left: plain, cooler, warmer. The ground wears
//! it strongly and with a pattern of its own (rows on the cooler, dots on the warmer), the background faintly.

use crate::model::ZoneIx;
use filemar_view::art::{mix, scale};

/// The colors the cooler and the warmer zones lean toward.
const COOL: u32 = 0xFF7088B8;
const WARM: u32 = 0xFFD8A860;
/// How far the ground leans toward them, and the background.
const GROUND_COOL: f32 = 0.2;
const GROUND_WARM: f32 = 0.18;
const WASH: f32 = 0.08;
/// The ground's patterns: every how many pixels a row of the cooler zones, a dot of the warmer.
const ROW_EVERY: i32 = 6;
const DOT_EVERY: i32 = 5;

/// A zone's tint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ZoneTint {
    Plain,
    Cool,
    Warm,
}

impl ZoneTint {
    /// The tint of `zone`.
    pub(super) fn of(zone: ZoneIx) -> ZoneTint {
        match zone.place() % 3 {
            0 => ZoneTint::Plain,
            1 => ZoneTint::Cool,
            _ => ZoneTint::Warm,
        }
    }

    /// Ground pixel `p` at world pixel `(wx, wy)` in this tint.
    pub(super) fn on_ground(self, p: u32, wx: i32, wy: i32) -> u32 {
        match self {
            ZoneTint::Plain => p,
            ZoneTint::Cool => {
                let row = if wy.rem_euclid(ROW_EVERY) == 0 { 0.9 } else { 1.0 };
                scale(mix(p, COOL, GROUND_COOL), 0.94 * row)
            }
            ZoneTint::Warm => {
                let dot = if wx.rem_euclid(DOT_EVERY) == 0 && wy.rem_euclid(DOT_EVERY) == 0 { 1.15 } else { 1.0 };
                scale(mix(p, WARM, GROUND_WARM), 1.04 * dot)
            }
        }
    }

    /// Background pixel `p` in this tint.
    pub(super) fn on_backdrop(self, p: u32) -> u32 {
        match self {
            ZoneTint::Plain => p,
            ZoneTint::Cool => mix(p, COOL, WASH),
            ZoneTint::Warm => mix(p, WARM, WASH),
        }
    }
}

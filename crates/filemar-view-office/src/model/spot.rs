//! `Spot`: a place on the cork.

use serde::{Deserialize, Serialize};

/// Where something hangs on a pinboard: the shares of the cork's width and height left of and above it, 0 to 1 each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "StoredSpot")]
pub struct Spot {
    x: f32,
    y: f32,
}

/// A spot as a file holds it, wherever its numbers lie.
#[derive(Default, Deserialize)]
#[serde(default)]
struct StoredSpot {
    x: f32,
    y: f32,
}

impl From<StoredSpot> for Spot {
    fn from(stored: StoredSpot) -> Spot {
        Spot::new(stored.x, stored.y)
    }
}

impl Spot {
    /// The free cork beside the calendar, for a paper that was not hung anywhere by hand.
    pub(super) const BESIDE_CALENDAR: Spot = Spot { x: 0.82, y: 0.3 };

    /// The spot at `x` and `y`, moved onto the cork where they lie beside it.
    pub fn new(x: f32, y: f32) -> Spot {
        // A value that is no number passes `clamp`, but has no place on the cork.
        let share = |value: f32| if value.is_nan() { 0.0 } else { value.clamp(0.0, 1.0) };
        Spot { x: share(x), y: share(y) }
    }

    pub fn x(self) -> f32 {
        self.x
    }

    pub fn y(self) -> f32 {
        self.y
    }
}

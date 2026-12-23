//! A place to stand in a level: where along it, and how high. Files, folders, the ways at the ends and the character
//! each carry their own, so what is drawn, clicked or walked to asks the thing itself for its height.

use super::storey::GROUND;

/// A place where feet stand (tiles, `y` grows downwards).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spot {
    pub x: f32,
    /// The top of what is stood on.
    pub y: f32,
}

impl Spot {
    /// The spot on the ground at `x`.
    pub(crate) const fn on_ground(x: f32) -> Spot {
        Spot { x, y: GROUND }
    }

    /// The spot `dx` tiles to the right, as high as this one.
    pub(crate) const fn beside(self, dx: f32) -> Spot {
        Spot { x: self.x + dx, ..self }
    }

    /// How far it is from here to `other` as the crow flies (tiles).
    pub(crate) fn distance(self, other: Spot) -> f32 {
        (self.x - other.x).hypot(self.y - other.y)
    }

    /// The spot `k` of the way from here to `other`.
    pub(crate) fn towards(self, other: Spot, k: f32) -> Spot {
        Spot { x: self.x + (other.x - self.x) * k, y: self.y + (other.y - self.y) * k }
    }
}

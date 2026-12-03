//! The two screen directions: [`Axis`], the direction a measure or a move goes along (a scroll bar, a drag), and
//! [`Orientation`], how a view lies on screen (a setting the user flips), with its stored form.

use crate::geom::{Rect, V2};

/// One of the two screen directions: across (x) or down (y).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Axis {
    Horizontal,
    Vertical,
}

impl Axis {
    /// Both, the vertical one first.
    pub const BOTH: [Axis; 2] = [Axis::Vertical, Axis::Horizontal];

    /// The part of `v` along this axis.
    pub fn of(self, v: V2) -> f32 {
        match self {
            Axis::Horizontal => v.x,
            Axis::Vertical => v.y,
        }
    }

    /// Sets the part of `v` along this axis to `value`.
    pub fn set(self, v: &mut V2, value: f32) {
        match self {
            Axis::Horizontal => v.x = value,
            Axis::Vertical => v.y = value,
        }
    }

    /// The extent of `r` along this axis.
    pub fn len(self, r: Rect) -> f32 {
        match self {
            Axis::Horizontal => r.width(),
            Axis::Vertical => r.height(),
        }
    }

    /// Where `r` starts along this axis: its left or top edge.
    pub fn start(self, r: Rect) -> f32 {
        match self {
            Axis::Horizontal => r.left(),
            Axis::Vertical => r.top(),
        }
    }
}

/// How a view lies on screen: running from left to right, or hanging from top to bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Orientation {
    #[default]
    Horizontal,
    Vertical,
}

impl Orientation {
    /// The other orientation.
    pub fn flipped(self) -> Orientation {
        match self {
            Orientation::Horizontal => Orientation::Vertical,
            Orientation::Vertical => Orientation::Horizontal,
        }
    }
}

/// [`Orientation`] in its stored form, a bool that is true for [`Orientation::Vertical`] (a view's `vertical`
/// setting): `#[serde(rename = "vertical", with = "filemar_ui_base::axis::vertical_flag")]`.
pub mod vertical_flag {
    use super::Orientation;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(orientation: &Orientation, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bool(*orientation == Orientation::Vertical)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Orientation, D::Error> {
        Ok(if bool::deserialize(d)? { Orientation::Vertical } else { Orientation::Horizontal })
    }
}

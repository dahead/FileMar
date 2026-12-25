//! The floating mode: the interface hovers off the window's ground, made of a material the user chooses.

use filemar_i18n::{Choice, tr_mark};
use serde::{Deserialize, Serialize};

/// What the interface is made of while it floats.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FloatingMaterial {
    #[default]
    Glass,
    Neon,
    Plastic,
}

impl Choice for FloatingMaterial {
    const ALL: &'static [FloatingMaterial] =
        &[FloatingMaterial::Glass, FloatingMaterial::Neon, FloatingMaterial::Plastic];

    fn label(self) -> &'static str {
        match self {
            FloatingMaterial::Glass => tr_mark!("floating.glass"),
            FloatingMaterial::Neon => tr_mark!("floating.neon"),
            FloatingMaterial::Plastic => tr_mark!("floating.plastic"),
        }
    }
}

/// A strength of the mode: a whole number kept in its range, stored as that number.
macro_rules! strength {
    ($(#[$doc:meta])* $name:ident, $min:literal ..= $max:literal, default $default:literal) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(from = "u32", into = "u32")]
        pub struct $name(u32);

        impl $name {
            pub const MIN: u32 = $min;
            pub const MAX: u32 = $max;

            pub fn new(value: u32) -> Self {
                $name(value.clamp(Self::MIN, Self::MAX))
            }

            pub fn get(self) -> u32 {
                self.0
            }
        }

        impl Default for $name {
            fn default() -> Self {
                $name($default)
            }
        }

        impl From<u32> for $name {
            fn from(value: u32) -> Self {
                Self::new(value)
            }
        }

        impl From<$name> for u32 {
            fn from(value: $name) -> Self {
                value.0
            }
        }
    };
}

strength! {
    /// How high everything hovers, in percent of the usual height.
    FloatingHeight, 0..=200, default 100
}
strength! {
    /// How strongly the accent color glows around what hovers, in percent.
    FloatingGlow, 0..=100, default 50
}
strength! {
    /// How much of what lies behind shows through, in percent.
    SeeThrough, 0..=100, default 55
}
strength! {
    /// How far the layers shift against each other with the pointer, in percent of the usual way.
    Parallax, 0..=300, default 100
}
strength! {
    /// The radius of the corners in points.
    Rounding, 4..=16, default 9
}

impl FloatingHeight {
    /// 1 for the usual height.
    pub fn factor(self) -> f32 {
        self.0 as f32 / 100.0
    }
}

impl Parallax {
    /// 1 for the usual way.
    pub fn factor(self) -> f32 {
        self.0 as f32 / 100.0
    }
}

impl FloatingGlow {
    /// 0 to 1.
    pub fn share(self) -> f32 {
        self.0 as f32 / 100.0
    }
}

impl SeeThrough {
    /// 0 to 1.
    pub fn share(self) -> f32 {
        self.0 as f32 / 100.0
    }
}

/// The floating mode's settings. Off, it keeps its material and strengths for the next time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Floating {
    #[serde(rename = "floating")]
    pub on: bool,
    #[serde(rename = "floating_material")]
    pub material: FloatingMaterial,
    #[serde(rename = "floating_height")]
    pub height: FloatingHeight,
    #[serde(rename = "floating_glow")]
    pub glow: FloatingGlow,
    #[serde(rename = "floating_see_through")]
    pub see_through: SeeThrough,
    #[serde(rename = "floating_parallax")]
    pub parallax: Parallax,
    #[serde(rename = "floating_rounding")]
    pub rounding: Rounding,
}

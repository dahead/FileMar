//! What the land and its trees look like in each season ([`SeasonLook`]).

use super::outside::color;
use super::tree::{Dress, Foliage};
use crate::model::Season;
use gpui::space::glam::Vec3;

/// A color in the shade or where it is darkest, and in the light.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shades(Vec3, Vec3);

impl Shades {
    fn new(dark: u32, light: u32) -> Shades {
        Shades(color(dark), color(light))
    }

    pub(super) fn at(self, light: f32) -> Vec3 {
        self.0.lerp(self.1, light)
    }
}

/// What is strewn over the meadow.
#[derive(Clone, Copy, Debug)]
pub(super) enum Strewn {
    /// Flowers with a yellow middle.
    Flowers {
        colors: [u32; 4],
        many: f32,
    },
    /// Leaves that fell from the trees.
    Leaves {
        colors: [u32; 4],
        many: f32,
    },
    Nothing,
}

impl Strewn {
    pub(super) fn colors(self) -> Option<[u32; 4]> {
        match self {
            Strewn::Flowers { colors, .. } | Strewn::Leaves { colors, .. } => Some(colors),
            Strewn::Nothing => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct SeasonLook {
    /// At their foot and at their top.
    pub(super) mountains: Shades,
    pub(super) woods: Shades,
    /// The color of some of the trees in the woods.
    pub(super) between: Shades,
    pub(super) hills: Shades,
    pub(super) meadow: Shades,
    /// How much of the single tufts and blades is seen; snow covers them.
    pub(super) blades: f32,
    /// What the meadow fades to in the distance.
    pub(super) haze: Vec3,
    pub(super) strewn: Strewn,
    pub(super) trees: Dress,
}

impl SeasonLook {
    pub(super) fn of(season: Season) -> SeasonLook {
        let bark = color(0x5c4630);
        match season {
            Season::Spring => SeasonLook {
                mountains: Shades::new(0x9db7cf, 0xcfdde8),
                woods: Shades::new(0x5f8f58, 0xa9cf86),
                between: Shades::new(0xb98a92, 0xecc9cf),
                hills: Shades::new(0x93c564, 0xcbe08a),
                meadow: Shades::new(0x5aa638, 0x9ed656),
                blades: 1.0,
                haze: color(0xbcdc92),
                strewn: Strewn::Flowers { colors: [0xfdfbf2, 0xffd93b, 0xf6a8c0, 0xb79be8], many: 1.9 },
                trees: Dress {
                    trunk: bark,
                    twigs: color(0x7a5a48),
                    foliage: Some(Foliage {
                        shaded: color(0xc27890),
                        lit: color(0xffdce6),
                        other: color(0xf3a3ba),
                        dense: 0.85,
                    }),
                },
            },
            Season::Summer => SeasonLook {
                mountains: Shades::new(0x9db7cf, 0xb9ccd9),
                woods: Shades::new(0x4f7a62, 0x7fa487),
                between: Shades::new(0x4f7a62, 0x7fa487),
                hills: Shades::new(0x86b368, 0xb4cc7c),
                meadow: Shades::new(0x4f8f36, 0x86bb4c),
                blades: 1.0,
                haze: color(0xa9c987),
                strewn: Strewn::Flowers { colors: [0xfdfbf2, 0xffd93b, 0xfdfbf2, 0xe8608a], many: 1.0 },
                trees: Dress {
                    trunk: bark,
                    twigs: bark,
                    foliage: Some(Foliage {
                        shaded: color(0x2f5f2c),
                        lit: color(0x7eab45),
                        other: color(0x6b9f3c),
                        dense: 1.0,
                    }),
                },
            },
            Season::Autumn => SeasonLook {
                mountains: Shades::new(0xa3b3c6, 0xc4cbd3),
                woods: Shades::new(0x5f6e3e, 0xa3954e),
                between: Shades::new(0x9a4a24, 0xe09a3c),
                hills: Shades::new(0xa39a55, 0xd2be72),
                meadow: Shades::new(0x728a38, 0xaeac4e),
                blades: 1.0,
                haze: color(0xc9bd80),
                strewn: Strewn::Leaves { colors: [0xd9772a, 0xf0b43a, 0xb8481f, 0xe39a34], many: 1.7 },
                trees: Dress {
                    trunk: bark,
                    twigs: bark,
                    foliage: Some(Foliage {
                        shaded: color(0xa8481c),
                        lit: color(0xf5bd3c),
                        other: color(0xe2702a),
                        dense: 0.95,
                    }),
                },
            },
            Season::Winter => SeasonLook {
                mountains: Shades::new(0xb4c7da, 0xe9f0f6),
                woods: Shades::new(0x566d70, 0xa9bcc2),
                between: Shades::new(0x8197a0, 0xe4edf2),
                hills: Shades::new(0xd3e0ec, 0xf3f7fb),
                meadow: Shades::new(0xcfdeec, 0xf8fbfe),
                blades: 0.12,
                haze: color(0xe6eef6),
                strewn: Strewn::Nothing,
                trees: Dress { trunk: color(0x6b5647), twigs: color(0xf2f7fc), foliage: None },
            },
        }
    }
}

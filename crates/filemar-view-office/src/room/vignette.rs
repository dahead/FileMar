//! Small square paintings of the seasons ([`vignette`]): a large tree on a hill between two small ones.

use super::outside::{Scatter, color};
use super::season_look::SeasonLook;
use super::tree::{Detail, Tree, fir};
use crate::model::Season;
use filemar_view::explore::pixel_canvas::PixelCanvas;
use gpui::space::glam::{Vec2, Vec3};

/// The sky above and near the ground.
fn sky(season: Season) -> (Vec3, Vec3) {
    let (above, below) = match season {
        Season::Spring => (0xf2cf6a, 0xfff3c4),
        Season::Summer => (0x4aa3e0, 0xc9e8fa),
        Season::Autumn => (0x7fb4d8, 0xf6ead2),
        Season::Winter => (0x3f9ada, 0xdcf0fb),
    };
    (color(above), color(below))
}

/// The painting of `season`, `size` pixels wide and high.
pub(crate) fn vignette(season: Season, size: usize) -> PixelCanvas {
    /// The hill's top and how much lower it is at the sides, and the trees' feet: shares of the painting, y up.
    const HILL: f32 = 0.17;
    const FALLS: f32 = 0.22;
    const FOOT: Vec2 = Vec2::new(0.5, 0.1);
    const HEIGHT: f32 = 0.86;
    const FIRS: [Vec2; 2] = [Vec2::new(0.1, 0.13), Vec2::new(0.9, 0.13)];
    const FIR_HEIGHT: f32 = 0.2;
    /// Leaves or flowers on the hill.
    const SPOTS: usize = 46;
    let look = SeasonLook::of(season);
    let (above, below) = sky(season);
    let mut scatter = Scatter(31);
    let tree = Tree::grown(FOOT, HEIGHT, Detail::Near, look.trees, &mut scatter);
    let spots: Vec<(Vec2, Vec3)> = look.strewn.colors().map_or_else(Vec::new, |colors| {
        let mut spot = |index: usize| {
            let at = Vec2::new(scatter.next(), scatter.next() * (HILL - 0.03));
            (at, color(colors[index % colors.len()]))
        };
        (0..SPOTS).map(&mut spot).collect()
    });
    let pixel = |index: usize| {
        /// How flat the spots lie, and their radius.
        const FLAT: Vec2 = Vec2::new(1.0, 2.0);
        const RADIUS: f32 = 0.009;
        let (x, y) = (index % size, index / size);
        let at = Vec2::new(x as f32 + 0.5, (size - y) as f32 - 0.5) / size as f32;
        let hill = HILL - (at.x - 0.5).powi(2) * FALLS;
        let mut seen = below.lerp(above, ((at.y - HILL) / (1.0 - HILL)).clamp(0.0, 1.0));
        let on_hill = ((hill - at.y) * size as f32 + 0.5).clamp(0.0, 1.0);
        seen = seen.lerp(look.meadow.at((at.y / HILL).clamp(0.0, 1.0)), on_hill);
        if let Some((_, spot)) = spots.iter().find(|(spot, _)| ((at - spot) * FLAT).length() < RADIUS) {
            seen = seen.lerp(*spot, on_hill);
        }
        for foot in FIRS {
            seen = fir((at - foot) / FIR_HEIGHT, look.woods.at(0.0), look.woods.at(1.0)).unwrap_or(seen);
        }
        tree.over(seen, at)
    };
    let argb = |seen: Vec3| {
        let [red, green, blue] = (seen.clamp(Vec3::ZERO, Vec3::ONE) * 255.0).round().to_array().map(|part| part as u32);
        0xff00_0000 | red << 16 | green << 8 | blue
    };
    PixelCanvas { w: size, h: size, px: (0..size * size).map(|index| argb(pixel(index))).collect() }
}

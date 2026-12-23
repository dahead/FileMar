//! The painted sky outside the window, with sun, moon, clouds or stars.

use super::light::sun_towards;
use super::outside::{Direction, Dome, Scatter, color, mix, texture};
use crate::model::Daylight;
use gpui::space::Object;
use gpui::space::glam::{Vec2, Vec3};
use std::sync::LazyLock;

/// The picture's size in pixels: half the way around, and from straight above to a little below the horizon.
const WIDTH: usize = 1800;
const HEIGHT: usize = 950;
/// Pixels per degree.
const DENSITY: f32 = WIDTH as f32 / 180.0;
/// The day's light up to which stars are seen.
const STARS_UNTIL: f32 = 0.6;

/// The sky in `daylight`.
pub(super) fn sky(daylight: Daylight) -> Object {
    static DOME: LazyLock<Dome> = LazyLock::new(|| Dome {
        radius: 90.0,
        columns: 48,
        rows: 26,
        up: |share| (90.0 - share * HEIGHT as f32 / DENSITY).to_radians(),
        top: |_| 0.0,
    });
    DOME.object(texture(WIDTH, &Painting::of(daylight).pixels))
}

/// A place in the picture: degrees to the right and over the horizon.
fn place(aside: f32, up: f32) -> Vec2 {
    Vec2::new(90.0 + aside, 90.0 - up) * DENSITY
}

struct Painting {
    pixels: Vec<Vec3>,
}

impl Painting {
    fn of(daylight: Daylight) -> Painting {
        let mut painting = Painting { pixels: Vec::with_capacity(WIDTH * HEIGHT) };
        painting.air(daylight);
        if daylight.day() < STARS_UNTIL {
            painting.stars(daylight);
        }
        painting.sun_or_moon(daylight);
        painting.clouds(daylight);
        painting
    }

    fn air(&mut self, daylight: Daylight) {
        /// How high (degrees) the sky has its full color, and the part of the way down to the horizon it bends at.
        const FULL: f32 = 60.0;
        const BEND: f32 = 0.6;
        let (day, dusk) = (daylight.day(), daylight.dusk());
        let above = mix(0x0a1230, 0x4f97dc, day).lerp(color(0x4a5590), dusk * 0.6);
        let middle = mix(0x1a2547, 0x9fcdf0, day).lerp(color(0xe8977a), dusk * 0.8);
        let below = mix(0x2b3558, 0xdcecf3, day).lerp(color(0xffc27a), dusk);
        for y in 0..HEIGHT {
            let up = 90.0 - y as f32 / DENSITY;
            let at = (1.0 - up / FULL).clamp(0.0, 1.0);
            let row =
                if at < BEND { above.lerp(middle, at / BEND) } else { middle.lerp(below, (at - BEND) / (1.0 - BEND)) };
            self.pixels.extend(std::iter::repeat_n(row, WIDTH));
        }
    }

    fn stars(&mut self, daylight: Daylight) {
        const COUNT: usize = 420;
        let mut scatter = Scatter(11);
        let strength = 1.0 - daylight.day() / STARS_UNTIL;
        for _ in 0..COUNT {
            let at = place(scatter.next() * 180.0 - 90.0, scatter.next() * 75.0);
            let radius = 0.5 + scatter.next() * 1.1;
            self.ellipse(at, Vec2::splat(radius), Vec3::ONE, strength * radius / 2.0);
        }
    }

    /// The sun stands where its light in the room comes from.
    fn sun_or_moon(&mut self, daylight: Daylight) {
        const SUNK: f32 = -6.0;
        let height = daylight.height();
        if height > SUNK {
            let Direction { aside, up } = Direction::of(sun_towards(daylight, height));
            let at = place(aside.to_degrees(), up.to_degrees());
            let rim = mix(0xffb35a, 0xfff3c4, height / 20.0);
            const GLOW: f32 = 17.0 * DENSITY;
            const DISK: f32 = 2.6 * DENSITY;
            self.shape(at - GLOW, at + GLOW, |place| {
                let away = place.distance(at);
                let halo = (1.0 - away / GLOW).max(0.0);
                let disk = (DISK - away + 0.5).clamp(0.0, 1.0);
                (
                    color(0xffe2a0).lerp(rim.lerp(color(0xfffbe6), 1.0 - away / DISK), disk),
                    (halo * halo * 0.5).max(disk),
                )
            });
        } else {
            const MOON: f32 = 2.4 * DENSITY;
            const SHADOW: Vec2 = Vec2::new(11.0, -6.0);
            let at = place(-8.0, 16.0);
            let shadow = at + SHADOW;
            self.shape(at - MOON - 1.0, at + MOON + 1.0, |place| {
                let lit = (MOON - place.distance(at) + 0.5).clamp(0.0, 1.0);
                let dark = (MOON - 3.0 - place.distance(shadow) + 0.5).clamp(0.0, 1.0);
                (color(0xf5efd8), lit * (1.0 - dark))
            });
        }
    }

    /// Clouds with a flat lower side, each heaped up of soft balls.
    fn clouds(&mut self, daylight: Daylight) {
        /// Degrees to the right and over the horizon, and half the width in degrees.
        const CLOUDS: [(f32, f32, f32); 9] = [
            (-74.0, 19.0, 9.0),
            (-52.0, 9.5, 6.0),
            (-39.0, 24.0, 10.0),
            (-19.0, 11.0, 7.0),
            (-3.0, 20.0, 9.0),
            (12.0, 8.5, 5.0),
            (27.0, 26.0, 11.0),
            (48.0, 13.0, 8.0),
            (71.0, 22.0, 9.0),
        ];
        const BALLS: usize = 26;
        /// How much lower than wide a cloud is.
        const FLAT: f32 = 0.42;
        let (day, dusk) = (daylight.day(), daylight.dusk());
        let strength = 0.05 + day * 0.4;
        let lit = mix(0x39425f, 0xffffff, day).lerp(color(0xffd9b8), dusk * 0.7);
        let shade = mix(0x232b45, 0xc3d3e2, day).lerp(color(0xc98a8a), dusk * 0.7);
        let mut scatter = Scatter(23);
        for (aside, up, wide) in CLOUDS {
            for _ in 0..BALLS {
                let along = scatter.next() + scatter.next() - 1.0;
                let heap = (1.0 - along * along) * scatter.next();
                let radius = wide * (0.14 + 0.2 * (1.0 - along.abs()) * scatter.next());
                let at = place(aside + along * wide, up + (heap * FLAT) * wide);
                let shade = shade.lerp(lit, 0.35 + heap);
                self.soft(at, Vec2::new(1.25, 0.85) * radius * DENSITY, shade.min(Vec3::ONE), strength);
            }
        }
    }

    /// A ball whose edge gets lost.
    fn soft(&mut self, at: Vec2, radii: Vec2, color: Vec3, strength: f32) {
        self.shape(at - radii, at + radii, |place| {
            let inside = (1.0 - ((place - at) / radii).length_squared()).max(0.0);
            (color, inside * (2.0 - inside) * strength)
        });
    }

    fn ellipse(&mut self, at: Vec2, radii: Vec2, color: Vec3, strength: f32) {
        let smallest = radii.min_element();
        self.shape(at - radii - 1.0, at + radii + 1.0, |place| {
            let away = ((place - at) / radii).length();
            (color, ((1.0 - away) * smallest + 0.5).clamp(0.0, 1.0) * strength)
        });
    }

    /// Lays over each pixel between two corners the color `paint` gives for its middle, as much as it says (0 to 1).
    fn shape(&mut self, from: Vec2, to: Vec2, paint: impl Fn(Vec2) -> (Vec3, f32)) {
        let size = Vec2::new(WIDTH as f32, HEIGHT as f32);
        let (from, to) = (from.round().clamp(Vec2::ZERO, size), to.round().clamp(Vec2::ZERO, size));
        for y in from.y as usize..to.y as usize {
            for x in from.x as usize..to.x as usize {
                let (color, strength) = paint(Vec2::new(x as f32 + 0.5, y as f32 + 0.5));
                let pixel = &mut self.pixels[y * WIDTH + x];
                *pixel = pixel.lerp(color, strength.min(1.0));
            }
        }
    }
}

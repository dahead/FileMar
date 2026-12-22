//! What is seen through the window: a painted sky with sun, clouds or stars over a row of houses, far enough away to
//! move behind the window's frame as the viewer moves.

use crate::model::Daylight;
use gpui::space::glam::{Affine3A, Vec2, Vec3};
use gpui::space::{LinearRgb, Material, Mesh, Object, Picture, Texels, Texture, TextureMap};

/// The picture's size in pixels; everything on it is placed in them.
const WIDTH: usize = 1536;
const HEIGHT: usize = 768;
/// The size of the painted sky in meters and its middle.
const SIZE: Vec2 = Vec2::new(26.0, 13.0);
const MIDDLE: Vec3 = Vec3::new(-10.4, 3.4, 1.2);

/// The sky and the houses in `daylight`.
pub(super) fn outside(daylight: Daylight) -> Object {
    let texture = Texture::new(Texels::Colors, WIDTH as u32, HEIGHT as u32, Painting::of(daylight).rgba())
        .expect("the painting has four bytes for each of its pixels");
    let picture = TextureMap { texture, placement: Default::default() };
    Object {
        mesh: Mesh::rectangle(SIZE.x, SIZE.y).expect("a rectangle is a valid mesh"),
        material: Material {
            picture: Some(Picture::Texture(picture)),
            glow: LinearRgb::WHITE,
            // It is far away in truth: it must not keep the sun out.
            throws_shadow: false,
            ..Material::matte(LinearRgb::BLACK)
        },
        placement: Affine3A::from_translation(MIDDLE) * Affine3A::from_rotation_y(std::f32::consts::FRAC_PI_2),
    }
}

/// A color as on a screen, `0xrrggbb`.
fn color(rgb: u32) -> Vec3 {
    let part = |shift: u32| ((rgb >> shift) & 0xff) as f32 / 255.0;
    Vec3::new(part(16), part(8), part(0))
}

fn mix(from: u32, to: u32, part: f32) -> Vec3 {
    color(from).lerp(color(to), part.clamp(0.0, 1.0))
}

/// Numbers that look random and are the same each time, so that houses and stars stay where they are.
struct Scatter(u64);

impl Scatter {
    /// The next number, 0 to 1.
    fn next(&mut self) -> f32 {
        const FACTOR: u64 = 16807;
        const MODULUS: u64 = 2_147_483_647;
        self.0 = self.0 * FACTOR % MODULUS;
        self.0 as f32 / MODULUS as f32
    }
}

struct Painting {
    pixels: Vec<Vec3>,
}

impl Painting {
    fn of(daylight: Daylight) -> Painting {
        let mut painting = Painting { pixels: Vec::with_capacity(WIDTH * HEIGHT) };
        painting.sky(daylight);
        if daylight.day() < STARS_UNTIL {
            painting.stars(daylight);
        }
        painting.sun_or_moon(daylight);
        painting.clouds(daylight);
        painting.hills(daylight);
        painting.houses(daylight);
        painting
    }

    fn rgba(self) -> Vec<u8> {
        self.pixels
            .into_iter()
            .flat_map(|pixel| {
                let [red, green, blue] = (pixel * 255.0).round().to_array().map(|part| part as u8);
                [red, green, blue, u8::MAX]
            })
            .collect()
    }

    fn sky(&mut self, daylight: Daylight) {
        const HORIZON: f32 = 600.0;
        const BEND: f32 = 0.6;
        let (day, dusk) = (daylight.day(), daylight.dusk());
        let above = mix(0x0a1230, 0x5c9fdb, day).lerp(color(0x4a5590), dusk * 0.6);
        let middle = mix(0x1a2547, 0xa9d2ef, day).lerp(color(0xe8977a), dusk * 0.8);
        let below = mix(0x2b3558, 0xdcecf3, day).lerp(color(0xffc27a), dusk);
        for y in 0..HEIGHT {
            let at = (y as f32 / HORIZON).min(1.0);
            let row =
                if at < BEND { above.lerp(middle, at / BEND) } else { middle.lerp(below, (at - BEND) / (1.0 - BEND)) };
            self.pixels.extend(std::iter::repeat_n(row, WIDTH));
        }
    }

    fn stars(&mut self, daylight: Daylight) {
        const COUNT: usize = 170;
        let mut scatter = Scatter(11);
        let strength = 1.0 - daylight.day() / STARS_UNTIL;
        for _ in 0..COUNT {
            let at = Vec2::new(scatter.next() * WIDTH as f32, scatter.next() * 500.0);
            let radius = 0.5 + scatter.next() * 1.3;
            self.ellipse(at, Vec2::splat(radius), Vec3::ONE, strength * radius / 2.0);
        }
    }

    fn sun_or_moon(&mut self, daylight: Daylight) {
        const SUNK: f32 = -6.0;
        let height = daylight.height();
        if height > SUNK {
            let at = Vec2::new(520.0 + 560.0 * daylight.way(), 520.0 - height * 9.0);
            let rim = mix(0xffb35a, 0xfff3c4, height / 20.0);
            const GLOW: f32 = 170.0;
            const DISK: f32 = 30.0;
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
            const MOON: f32 = 27.0;
            let (at, shadow) = (Vec2::new(860.0, 250.0), Vec2::new(872.0, 243.0));
            self.shape(at - MOON - 1.0, at + MOON + 1.0, |place| {
                let lit = (MOON - place.distance(at) + 0.5).clamp(0.0, 1.0);
                let dark = (MOON - 3.0 - place.distance(shadow) + 0.5).clamp(0.0, 1.0);
                (color(0xf5efd8), lit * (1.0 - dark))
            });
        }
    }

    fn clouds(&mut self, daylight: Daylight) {
        const CLOUDS: [(f32, f32, f32); 3] = [(300.0, 210.0, 1.0), (760.0, 150.0, 0.8), (1120.0, 270.0, 1.2)];
        const PUFFS: [(f32, f32, f32); 4] =
            [(-46.0, 8.0, 24.0), (-14.0, -5.0, 34.0), (26.0, 0.0, 29.0), (58.0, 10.0, 19.0)];
        let strength = daylight.day() * 0.6;
        for (x, y, size) in CLOUDS {
            for (aside, down, radius) in PUFFS {
                let at = Vec2::new(x + aside * size, y + down * size);
                self.ellipse(at, Vec2::new(1.4, 0.7) * radius * size, Vec3::ONE, strength);
            }
        }
    }

    fn hills(&mut self, daylight: Daylight) {
        let green = mix(0x141b30, 0x8fae93, daylight.day());
        self.shape(Vec2::new(0.0, 480.0), Vec2::new(WIDTH as f32, HEIGHT as f32), |place| {
            let ridge = 552.0 - 22.0 * (place.x * 0.0062).sin() - 12.0 * (place.x * 0.0137 + 1.0).sin();
            (green, (place.y - ridge).clamp(0.0, 1.0))
        });
    }

    fn houses(&mut self, daylight: Daylight) {
        const COUNT: usize = 17;
        const STREET: f32 = 96.0;
        const GROUND: f32 = 690.0;
        const WINDOWS_LIT_UNTIL: f32 = 0.45;
        let day = daylight.day();
        let mut scatter = Scatter(7);
        for house in 0..COUNT {
            let left = house as f32 * STREET - 40.0 + scatter.next() * 20.0;
            let (width, height) = (88.0 + scatter.next() * 34.0, 70.0 + scatter.next() * 80.0);
            let (roof, tone) = (26.0 + scatter.next() * 30.0, scatter.next());
            let top = GROUND - height;
            let wall = color(0x1a1f31).lerp(mix(0xe0c9a6, 0xc9a58d, tone), day * 0.92);
            self.shape(Vec2::new(left, top), Vec2::new(left + width, HEIGHT as f32), |_| (wall, 1.0));
            let tiles = color(0x10131f).lerp(mix(0xa5553d, 0x6d5048, tone), day);
            let (half, middle) = (width / 2.0 + 6.0, left + width / 2.0);
            self.shape(Vec2::new(middle - half, top - roof), Vec2::new(middle + half, top), |place| {
                let edge = (place.y - (top - roof)) / roof * half;
                (tiles, (edge - (place.x - middle).abs()).clamp(0.0, 1.0))
            });
            for pane in 0..6 {
                let lit = scatter.next() > 0.45 && day < WINDOWS_LIT_UNTIL;
                let glass = if lit { color(0xffcf78) } else { mix(0x0c1020, 0x6f8796, day) };
                let (column, row) = ((pane % 3) as f32, (pane / 3) as f32);
                let at = Vec2::new(left + 14.0 + column * (width - 26.0) / 3.0, top + 16.0 + row * 34.0);
                self.shape(at, at + Vec2::new(14.0, 19.0), |_| (glass, 1.0));
            }
        }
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

/// The day's light up to which stars are seen.
const STARS_UNTIL: f32 = 0.6;

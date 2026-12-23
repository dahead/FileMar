//! What is seen through the window: the [`sky`](super::sky) over a [`meadow`](super::meadow). Both lie on a large half
//! dome around the window, so that they fill it from wherever one looks through, and move behind its frame as the viewer
//! moves.

use super::meadow::Land;
use super::{Thing, sky};
use crate::model::Daylight;
use gpui::space::glam::{Affine2, Affine3A, Vec2, Vec3};
use gpui::space::{LinearRgb, Material, Mesh, Object, Picture, Texels, Texture, TextureMap, Vertex};
use std::f32::consts::{FRAC_PI_2, PI};

/// The middle of the domes: that of the window's outer side.
const MIDDLE: Vec3 = Vec3::new(super::LEFT_WALL - 0.2, 1.575, 1.2);

/// Sky and `land` in `daylight`, and the wall that keeps them out of sight beside the window.
pub(super) fn outside(daylight: Daylight, land: &Land) -> [(Object, Option<Thing>); 3] {
    [(sky::sky(daylight), Some(Thing::Window)), (land.lit(daylight), Some(Thing::Window)), (wall(), None)]
}

/// The room is open towards the viewer: there the window's wall goes on, so that nobody looks past its end.
fn wall() -> Object {
    /// Where the room ends, and how far the wall goes on in each direction.
    const FROM: f32 = 4.6;
    const FAR: f32 = 100.0;
    let turned = Affine3A::from_rotation_y(FRAC_PI_2);
    Object {
        mesh: Mesh::rectangle(FAR, 2.0 * FAR).expect("a rectangle is a valid mesh"),
        // The color of the room's plaster.
        material: Material { throws_shadow: false, ..Material::matte(LinearRgb::new(0.863, 0.804, 0.69)) },
        placement: Affine3A::from_translation(Vec3::new(super::LEFT_WALL, 0.0, FROM + FAR / 2.0)) * turned,
    }
}

/// Where one looks from the middle of the window, in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Direction {
    /// From straight ahead to the right; a quarter turn to either side is along the wall.
    pub(super) aside: f32,
    /// Over the horizon.
    pub(super) up: f32,
}

impl Direction {
    pub(super) fn of(towards: Vec3) -> Direction {
        Direction { aside: (-towards.z).atan2(-towards.x), up: towards.normalize().y.asin() }
    }

    fn towards(self) -> Vec3 {
        let (sin, cos) = self.aside.sin_cos();
        Vec3::new(-cos * self.up.cos(), self.up.sin(), -sin * self.up.cos())
    }
}

/// A part of a half dome that a picture is painted on: it goes from the wall on the left to that on the right.
pub(super) struct Dome {
    /// In meters.
    pub(super) radius: f32,
    /// Into how many columns and rows it is divided.
    pub(super) columns: usize,
    pub(super) rows: usize,
    /// How high (radians) over the horizon the picture is at a share of its height, from 0 at the top to 1.
    pub(super) up: fn(f32) -> f32,
    /// The share of the picture's height the dome begins at in a direction (radians) to the side; what is above is left
    /// out.
    pub(super) top: fn(f32) -> f32,
}

/// The direction to the side at a share of a picture's width.
pub(super) fn aside(share: f32) -> f32 {
    (share - 0.5) * PI
}

impl Dome {
    fn mesh(&self) -> Mesh {
        let line = self.columns + 1;
        let vertex = |index: usize| {
            let (column, row) = (index % line, index / line);
            let (u, down) = (column as f32 / self.columns as f32, row as f32 / self.rows as f32);
            let top = (self.top)(aside(u));
            let v = top + (1.0 - top) * down;
            let towards = Direction { aside: aside(u), up: (self.up)(v) }.towards();
            Vertex { position: (towards * self.radius).to_array(), normal: (-towards).to_array(), uv: [u, v] }
        };
        let vertices = (0..line * (self.rows + 1)).map(vertex).collect();
        let corners = |(row, column): (usize, usize)| {
            let upper = (row * line + column) as u32;
            let lower = upper + line as u32;
            [lower, lower + 1, upper + 1, lower, upper + 1, upper]
        };
        let faces = (0..self.rows).flat_map(|row| (0..self.columns).map(move |column| (row, column)));
        Mesh::new(vertices, faces.flat_map(corners).collect()).expect("the dome has all its corners")
    }

    /// The dome with `painting` on it.
    pub(super) fn object(&self, painting: Texture) -> Object {
        // The picture repeats beyond its edges: half a pixel of them is left out.
        let size = Vec2::new(painting.width() as f32, painting.height() as f32);
        let placement = Affine2::from_scale_angle_translation(1.0 - 1.0 / size, 0.0, 0.5 / size);
        Object {
            mesh: self.mesh(),
            material: Material {
                picture: Some(Picture::Texture(TextureMap { texture: painting, placement })),
                glow: LinearRgb::WHITE,
                // It is far away in truth: it must not keep the sun out.
                throws_shadow: false,
                ..Material::matte(LinearRgb::BLACK)
            },
            placement: Affine3A::from_translation(MIDDLE),
        }
    }
}

/// `pixels` of colors as on a screen, row by row from the top, as a texture `width` pixels wide.
pub(super) fn texture(width: usize, pixels: &[Vec3]) -> Texture {
    let rgba = |pixel: &Vec3| {
        let [red, green, blue] = (*pixel * 255.0).round().to_array().map(|part| part as u8);
        [red, green, blue, u8::MAX]
    };
    let height = pixels.len() / width;
    Texture::new(Texels::Colors, width as u32, height as u32, pixels.iter().flat_map(rgba).collect())
        .expect("the painting has four bytes for each of its pixels")
}

/// A color as on a screen, `0xrrggbb`.
pub(super) fn color(rgb: u32) -> Vec3 {
    let part = |shift: u32| ((rgb >> shift) & 0xff) as f32 / 255.0;
    Vec3::new(part(16), part(8), part(0))
}

pub(super) fn mix(from: u32, to: u32, part: f32) -> Vec3 {
    color(from).lerp(color(to), part.clamp(0.0, 1.0))
}

/// Numbers that look random and are the same each time, so that trees, clouds and stars stay where they are.
pub(super) struct Scatter(pub(super) u64);

impl Scatter {
    /// The next number, 0 to 1.
    pub(super) fn next(&mut self) -> f32 {
        const FACTOR: u64 = 16807;
        const MODULUS: u64 = 2_147_483_647;
        self.0 = self.0 * FACTOR % MODULUS;
        self.0 as f32 / MODULUS as f32
    }
}

//! The shapes of what hangs on the board, and where it hangs: places on the cork are in meters from its upper left
//! corner, x to the right and y down. In space the board is around the origin, with the wall at z = 0.

use crate::room::{BOARD_HEIGHT, BOARD_WIDTH};
use filemar_ui_base::geom::{Rect, V2, v2};
use gpui::Rgba;
use gpui::space::glam::{Affine3A, Quat, Vec3};
use gpui::space::{LinearRgb, Material, Mesh, Object, Picture, Ray, Sheet, Sides, Vertex};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::LazyLock;

/// How far (meters) from the wall the cork's surface is.
pub(super) const CORK: f32 = 0.022;

/// The place in space of `at` on the board, `height` in front of the wall.
pub(super) fn in_space(at: V2, height: f32) -> Vec3 {
    Vec3::new(at.x - BOARD_WIDTH / 2.0, BOARD_HEIGHT / 2.0 - at.y, height)
}

/// The place on the board that `ray` meets `height` in front of the wall, also beside the board.
pub(super) fn on_board(ray: Ray, height: f32) -> Option<V2> {
    let far = (height - ray.origin.z) / ray.direction.z;
    let place = ray.origin + ray.direction * far;
    let at = v2(place.x + BOARD_WIDTH / 2.0, BOARD_HEIGHT / 2.0 - place.y);
    (far > 0.0 && far.is_finite()).then_some(at)
}

pub(crate) fn linear(color: Rgba) -> LinearRgb {
    /// The exponent that comes close to the curve of sRGB.
    const GAMMA: f32 = 2.2;
    LinearRgb::new(color.r.powf(GAMMA), color.g.powf(GAMMA), color.b.powf(GAMMA))
}

/// How a paper lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lie {
    Flat,
    /// Its lower edge bends away from the board.
    Curled,
}

/// A paper of one meter each way, whose lower part bends forward by `curl` meters.
fn paper_mesh(curl: f32) -> Mesh {
    const COLUMNS: usize = 6;
    const ROWS: usize = 8;
    let height = |u: f32, v: f32| curl * (v - 0.4).max(0.0).powf(2.0) * (0.65 + 0.7 * (u - 0.5).abs());
    let mut vertices = Vec::new();
    for row in 0..=ROWS {
        for column in 0..=COLUMNS {
            let (u, v) = (column as f32 / COLUMNS as f32, row as f32 / ROWS as f32);
            const NEAR: f32 = 0.01;
            let slope = |du: f32, dv: f32| (height(u + du, v + dv) - height(u - du, v - dv)) / (2.0 * NEAR);
            // y goes up while v goes down.
            let normal = Vec3::new(-slope(NEAR, 0.0), slope(0.0, NEAR), 1.0).normalize();
            vertices.push(Vertex { position: [u - 0.5, 0.5 - v, height(u, v)], normal: normal.to_array(), uv: [u, v] });
        }
    }
    let mut indices = Vec::new();
    let line = COLUMNS as u32 + 1;
    for row in 0..ROWS as u32 {
        for column in 0..COLUMNS as u32 {
            let upper = row * line + column;
            let lower = upper + line;
            indices.extend([lower, lower + 1, upper + 1, lower, upper + 1, upper]);
        }
    }
    Mesh::new(vertices, indices).expect("the grid has all its corners")
}

/// A pin with its needle's tip at the origin and its head up along y: its outline turned around that axis.
fn pin_mesh() -> Mesh {
    /// The outline from the needle to the top: radius and height in meters.
    const OUTLINE: [(f32, f32); 11] = [
        (0.0004, 0.0),
        (0.0007, 0.006),
        (0.0094, 0.006),
        (0.0094, 0.0078),
        (0.0062, 0.0095),
        (0.0042, 0.0125),
        (0.0046, 0.0205),
        (0.0078, 0.0228),
        (0.0084, 0.025),
        (0.0072, 0.0265),
        (0.0, 0.0268),
    ];
    const SIDES: usize = 20;
    turned_mesh(&OUTLINE, SIDES)
}

/// An `outline` of radius and height in meters turned around the y axis, seen from the side its points go up on. A point
/// given twice makes an edge there; the others are round.
pub(crate) fn turned_mesh(outline: &[(f32, f32)], sides: usize) -> Mesh {
    let normal_at = |index: usize| {
        let (before, after) = (outline[index.saturating_sub(1)], outline[(index + 1).min(outline.len() - 1)]);
        let (out, up) = (after.1 - before.1, before.0 - after.0);
        let length = out.hypot(up).max(f32::EPSILON);
        (out / length, up / length)
    };
    let mut vertices = Vec::new();
    for (index, &(radius, height)) in outline.iter().enumerate() {
        let (out, up) = normal_at(index);
        for side in 0..=sides {
            let turn = side as f32 / sides as f32;
            let (sin, cos) = (turn * TAU).sin_cos();
            vertices.push(Vertex {
                position: [radius * cos, height, radius * sin],
                normal: [out * cos, up, out * sin],
                uv: [turn, index as f32 / outline.len() as f32],
            });
        }
    }
    let line = sides as u32 + 1;
    let mut indices = Vec::new();
    for ring in 0..outline.len() as u32 - 1 {
        for side in 0..sides as u32 {
            let lower = ring * line + side;
            let upper = lower + line;
            indices.extend([lower, upper, upper + 1, lower, upper + 1, lower + 1]);
        }
    }
    Mesh::new(vertices, indices).expect("the outline has all its corners")
}

/// A box of one meter each way around the origin.
fn box_mesh() -> Mesh {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
        for out in [axis, -axis] {
            let across = Vec3::new(out.y, out.z, out.x);
            let up = out.cross(across);
            let first = vertices.len() as u32;
            for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                let corner = (out + across * (2.0 * u - 1.0) + up * (2.0 * v - 1.0)) / 2.0;
                vertices.push(Vertex { position: corner.to_array(), normal: out.to_array(), uv: [u, v] });
            }
            indices.extend([0, 1, 2, 0, 2, 3].map(|corner| first + corner));
        }
    }
    Mesh::new(vertices, indices).expect("a box has all its corners")
}

/// The shapes, made once: they are the same for every sheet and pin, which only scale them.
struct Shapes {
    flat: Mesh,
    curled: Mesh,
    pin: Mesh,
    block: Mesh,
}

static SHAPES: LazyLock<Shapes> = LazyLock::new(|| {
    /// How far (meters) the lower edge of a curled paper stands off, about.
    const CURL: f32 = 0.022;
    Shapes { flat: paper_mesh(0.0), curled: paper_mesh(CURL), pin: pin_mesh(), block: box_mesh() }
});

pub(crate) fn paper_material(sheet: Sheet) -> Material {
    /// How much light paper gives back: less than all, so that the sun on it does not outshine what is written.
    const WHITENESS: f32 = 0.6;
    /// The paper gives off a little light of its own, so that it is white in the shade too.
    const GLOW: f32 = 0.09;
    Material {
        picture: Some(Picture::Sheet(sheet)),
        roughness: 0.93,
        sides: Sides::Both,
        glow: LinearRgb::WHITE.times(GLOW),
        ..Material::matte(LinearRgb::WHITE.times(WHITENESS))
    }
}

/// The paper with `sheet` on it over `area` of the board, `height` in front of the wall and turned by `tilt` radians.
pub(super) fn paper(sheet: Sheet, area: Rect, height: f32, tilt: f32, lie: Lie) -> Object {
    let mesh = match lie {
        Lie::Flat => &SHAPES.flat,
        Lie::Curled => &SHAPES.curled,
    };
    let size = area.size();
    Object {
        mesh: mesh.clone(),
        material: paper_material(sheet),
        placement: Affine3A::from_scale_rotation_translation(
            Vec3::new(size.x, size.y, 1.0),
            Quat::from_rotation_z(tilt),
            in_space(area.center(), height),
        ),
    }
}

/// A paper of `size` with `sheet` on it, its middle at `placement`.
pub(crate) fn placed_paper(sheet: Sheet, size: V2, placement: Affine3A) -> Object {
    Object {
        mesh: SHAPES.flat.clone(),
        material: paper_material(sheet),
        placement: placement * Affine3A::from_scale(Vec3::new(size.x, size.y, 1.0)),
    }
}

/// The paper with `sheet` on it that is seen from nearby, such as the one the viewer holds before their eyes.
pub(crate) fn held_paper(sheet: Sheet, size: V2, placement: Affine3A) -> Object {
    /// So that it can be read at night too.
    const GLOW: f32 = 0.4;
    let mut paper = placed_paper(sheet, size, placement);
    paper.material.glow = LinearRgb::WHITE.times(GLOW);
    paper
}

/// A pin of `color` stuck in at `at`, `height` in front of the wall.
pub(super) fn pin(at: V2, height: f32, color: Rgba, scale: f32) -> Object {
    /// How far (radians) it leans up and aside, as pins do.
    const LEAN: (f32, f32) = (0.38, -0.32);
    /// The light on the round heads makes the colors paler than on paper.
    const DEEPER: f32 = 0.75;
    let material = Material { roughness: 0.25, ..Material::matte(linear(color).times(DEEPER)) };
    let turn = Quat::from_rotation_x(FRAC_PI_2 - LEAN.0) * Quat::from_rotation_z(LEAN.1);
    Object {
        mesh: SHAPES.pin.clone(),
        material,
        placement: Affine3A::from_scale_rotation_translation(Vec3::splat(scale), turn, in_space(at, height)),
    }
}

/// A block of `size` around `middle` in the room.
pub(crate) fn block(middle: Vec3, size: Vec3, color: Rgba, roughness: f32) -> Object {
    Object {
        mesh: SHAPES.block.clone(),
        material: Material { roughness, ..Material::matte(linear(color)) },
        placement: Affine3A::from_scale_rotation_translation(size, Quat::IDENTITY, middle),
    }
}

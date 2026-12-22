//! The computer's screen: a flat piece on the front of the monitor that gives off the light of what it shows.

use filemar_ui_base::geom::{V2, v2};
use gpui::space::glam::{Affine3A, Quat, Vec3};
use gpui::space::{LinearRgb, Material, Mesh, Object, Picture, Sheet, Vertex};
use std::sync::LazyLock;

/// Its width and height in meters.
pub(crate) const SCREEN_SIZE: V2 = v2(0.7, 0.4);
/// How far (radians) the monitor is turned towards the viewer.
const TURN: f32 = 0.42;

/// Its middle in the room.
pub(crate) fn screen_middle() -> Vec3 {
    Vec3::new(-1.49706, 1.085, 0.45657)
}

/// The direction it faces.
pub(crate) fn screen_front() -> Vec3 {
    Quat::from_rotation_y(TURN) * Vec3::Z
}

/// The screen with `sheet` on it.
pub(super) fn object(sheet: Sheet) -> Object {
    pane(sheet, SCREEN_SIZE, Affine3A::from_rotation_translation(Quat::from_rotation_y(TURN), screen_middle()))
}

/// A flat piece of `size` that gives off the light of what `sheet` shows.
pub(crate) fn pane(sheet: Sheet, size: V2, placement: Affine3A) -> Object {
    static PANE: LazyLock<Mesh> = LazyLock::new(|| {
        let corners = [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)];
        let vertex =
            |(u, v): (f32, f32)| Vertex { position: [u - 0.5, 0.5 - v, 0.0], normal: Vec3::Z.to_array(), uv: [u, v] };
        Mesh::new(corners.map(vertex).to_vec(), vec![0, 1, 2, 0, 2, 3]).expect("the pane has all its corners")
    });
    /// What the glass gives back of the light in the room, so little that it does not hide what the screen shows.
    const GLASS: f32 = 0.03;
    let material = Material {
        picture: Some(Picture::Sheet(sheet)),
        glow: LinearRgb::WHITE,
        roughness: 0.4,
        ..Material::matte(LinearRgb::WHITE.times(GLASS))
    };
    let placement = placement * Affine3A::from_scale(Vec3::new(size.x, size.y, 1.0));
    Object { mesh: PANE.clone(), material, placement }
}

//! The computer's screen: a flat piece on the front of the monitor that gives off the light of what it shows.

use filemar_ui_base::geom::{V2, v2};
use gpui::space::glam::{Affine3A, Quat, Vec3};
use gpui::space::{Body, LinearRgb, Material, Mesh, Object, Opacity, Picture, Sheet, Vertex};
use std::sync::LazyLock;

/// Its width and height in meters.
pub(crate) const SCREEN_SIZE: V2 = v2(0.7, 0.4);
/// How far (radians) the monitor is turned towards the viewer.
const TURN: f32 = 0.42;

/// Its middle as seen from the monitor's place.
const MIDDLE: Vec3 = Vec3::new(0.01744, 0.345, 0.03857);

/// The middle in the room of the screen of the monitor at `monitor`.
pub(crate) fn screen_middle(monitor: Affine3A) -> Vec3 {
    monitor.transform_point3(MIDDLE)
}

/// The direction it faces.
pub(crate) fn screen_front(monitor: Affine3A) -> Vec3 {
    monitor.transform_vector3(Quat::from_rotation_y(TURN) * Vec3::Z)
}

/// The screen of the monitor at `monitor` with `sheet` on it.
pub(super) fn object(sheet: Sheet, monitor: Affine3A) -> Object {
    pane(sheet, SCREEN_SIZE, monitor * Affine3A::from_rotation_translation(Quat::from_rotation_y(TURN), MIDDLE))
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
        // Covers all behind it, but is drawn with what can be seen through: when only its sheet changes, the room is
        // not drawn anew.
        body: Body::Glass(Opacity::FULL),
        picture: Some(Picture::Sheet(sheet)),
        glow: LinearRgb::WHITE,
        roughness: 0.4,
        ..Material::matte(LinearRgb::WHITE.times(GLASS))
    };
    let placement = placement * Affine3A::from_scale(Vec3::new(size.x, size.y, 1.0));
    Object { mesh: PANE.clone(), material, placement }
}

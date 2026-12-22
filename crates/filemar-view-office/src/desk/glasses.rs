//! The reading glasses: they lie on the desk until the user puts them on, which brings the board closer.

use gpui::space::glam::{Affine3A, Vec3};

/// Where the glasses are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Glasses {
    OnDesk,
    Worn,
}

/// How they lie at `place` on the desk.
pub(super) fn placement(place: Affine3A) -> Affine3A {
    const TURN: f32 = 0.28;
    const SCALE: f32 = 1.12;
    place * Affine3A::from_rotation_y(TURN) * Affine3A::from_scale(Vec3::splat(SCALE))
}

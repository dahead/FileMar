//! The reading glasses: they lie on the desk until the user puts them on, which brings the board closer.

use filemar_audio::sound::Sound;
use gpui::space::glam::{Affine3A, Vec3};

/// Where the glasses are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Glasses {
    #[default]
    OnDesk,
    Worn,
}

impl Glasses {
    /// What is heard when they come there.
    pub(crate) fn sound(self) -> Sound {
        match self {
            Glasses::OnDesk => Sound::SpectaclesDown,
            Glasses::Worn => Sound::SpectaclesOn,
        }
    }
}

/// How they lie at `place` on the desk.
pub(super) fn placement(place: Affine3A) -> Affine3A {
    const TURN: f32 = 0.28;
    const SCALE: f32 = 1.12;
    place * Affine3A::from_rotation_y(TURN) * Affine3A::from_scale(Vec3::splat(SCALE))
}

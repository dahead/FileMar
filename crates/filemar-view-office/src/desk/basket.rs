//! The waste basket under the desk: a crumpled paper for each of the last sheets thrown into it.

use crate::board::linear;
use crate::board::paper::sticky_paper;
use crate::keeper::keeper;
use crate::model::Discarded;
use filemar_ui_base::color::hex;
use gpui::space::glam::{Affine3A, Vec3};
use gpui::space::{LinearRgb, Ray};
use gpui::{App, Rgba};

/// Where it stands on the floor.
pub(crate) const BASKET: Vec3 = Vec3::new(0.98, 0.0, 0.5);

/// The papers that are seen in it, the lowest first.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Papers(Vec<Rgba>);

impl Papers {
    /// More would lie over its rim.
    const MOST: usize = 6;

    pub(super) fn now(cx: &App) -> Papers {
        let keeper = keeper(cx);
        let mut colors: Vec<Rgba> =
            keeper.basket(cx).lying(keeper.office(cx)).rev().take(Self::MOST).map(paper).collect();
        colors.reverse();
        Papers(colors)
    }

    /// Each paper's color with its place in the room.
    pub(crate) fn placed(&self) -> impl Iterator<Item = (LinearRgb, Affine3A)> + '_ {
        /// How far from the middle they lie, the height of the lowest two and of the next ones over them.
        const ASIDE: f32 = 0.052;
        const GROUND: f32 = 0.06;
        const LAYER: f32 = 0.058;
        self.0.iter().enumerate().map(|(index, color)| {
            let turn = index as f32 * 2.0;
            let up = GROUND + (index / 2) as f32 * LAYER;
            let at = BASKET + Vec3::new(turn.cos() * ASIDE, up, turn.sin() * ASIDE);
            let turned = Affine3A::from_rotation_y(turn * 1.7) * Affine3A::from_rotation_x(turn);
            (linear(*color), Affine3A::from_translation(at) * turned)
        })
    }
}

fn paper(discarded: &Discarded) -> Rgba {
    const CARD: Rgba = hex(0xF4EFE4);
    discarded.sticky_color().map_or(CARD, sticky_paper)
}

/// Whether what is held along `sight` is over the basket or in it.
pub(crate) fn is_over(sight: Ray) -> bool {
    /// Half its width and its height, with some room around: the user aims with a paper before it.
    const HALF: f32 = 0.19;
    const HEIGHT: f32 = 0.42;
    let far = (BASKET.z - sight.origin.z) / sight.direction.z;
    let at = sight.origin + sight.direction * far;
    far > 0.0 && far.is_finite() && (at.x - BASKET.x).abs() < HALF && (0.0..HEIGHT).contains(&at.y)
}

//! The stack of sticky notes on the desk: a layer of each color.

use crate::board::block;
use crate::board::paper::sticky_paper;
use crate::model::StickyColor;
use gpui::space::Object;
use gpui::space::glam::{Affine3A, Vec3};

/// Its layers, the lowest first, at `placement`.
pub(super) fn layers(placement: Affine3A) -> [Object; 5] {
    const LAYER: Vec3 = Vec3::new(0.1, 0.007, 0.1);
    const ROUGHNESS: f32 = 0.9;
    let colors = [StickyColor::Orange, StickyColor::Blue, StickyColor::Green, StickyColor::Pink, StickyColor::Yellow];
    let mut index = 0.0;
    colors.map(|color| {
        let middle = Vec3::Y * LAYER.y * (index + 0.5);
        index += 1.0;
        block(middle, LAYER, sticky_paper(color), ROUGHNESS).moved(placement)
    })
}

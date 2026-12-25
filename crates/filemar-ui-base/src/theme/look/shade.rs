//! Shadows and lines of light as the looks put them together; none of them takes any room.

use crate::color::hex;
use gpui::{BoxShadow, Rgba, px};

const BLACK: Rgba = hex(0x000000);

/// `c`, see-through.
pub(super) fn alpha(c: Rgba, a: f32) -> Rgba {
    Rgba { a, ..c }
}

/// A shadow outside, `y` below, `blur` soft and `spread` wider.
pub(super) fn shadow(y: f32, blur: f32, spread: f32, strength: f32) -> BoxShadow {
    BoxShadow::new(px(0.0), px(y), alpha(BLACK, strength).into()).blur_radius(px(blur)).spread_radius(px(spread))
}

/// A sharp line of 1 pixel straight below.
pub(super) fn line_below(color: Rgba) -> BoxShadow {
    BoxShadow::new(px(0.0), px(1.0), color.into())
}

/// A sharp line inside along the left edge, `width` wide.
pub(super) fn beside(color: Rgba, width: f32) -> BoxShadow {
    BoxShadow::new(px(width), px(0.0), color.into()).inset()
}

/// Light or shade inside, from the top edge.
pub(super) fn inner(y: f32, blur: f32, spread: f32, color: Rgba) -> BoxShadow {
    BoxShadow::new(px(0.0), px(y), color.into()).blur_radius(px(blur)).spread_radius(px(spread)).inset()
}

/// The shade inside something hollow.
pub(super) fn hollow(y: f32, blur: f32, strength: f32) -> BoxShadow {
    inner(y, blur, 0.0, alpha(BLACK, strength))
}

/// An outline inside the edge.
pub(super) fn ring(color: Rgba, width: f32) -> BoxShadow {
    inner(0.0, 0.0, width, color)
}

/// A solid frame `width` wide around an element.
pub(super) fn around(color: Rgba, width: f32) -> BoxShadow {
    BoxShadow::new(px(0.0), px(0.0), color.into()).spread_radius(px(width))
}

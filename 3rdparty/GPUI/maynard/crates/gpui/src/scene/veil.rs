//! maynard: a veil over what a window has painted so far. It softens and tints the picture beneath it, so that what is
//! painted after it stands out, and leaves areas clear that belong to that.

use super::{DrawOrder, Primitive, Scene};
use crate::{Bounds, ContentMask, Corners, DevicePixels, Hsla, Pixels, Rgba, ScaledPixels, Size};
use std::rc::Rc;

/// How a veil changes what lies beneath it, for [`crate::Window::paint_veil`].
#[derive(Clone, Debug)]
pub struct Veil {
    /// How far details are smeared: the standard deviation of the blur.
    pub blur: Pixels,
    /// Laid over the smeared picture; its alpha says how much of it shows.
    pub tint: Hsla,
    /// What stays as it was painted.
    pub clear: Vec<ClearArea>,
}

/// A part of the window that a [`Veil`] leaves as it is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClearArea {
    /// Where it is in the window.
    pub bounds: Bounds<Pixels>,
    /// How round its corners are.
    pub corner_radii: Corners<Pixels>,
}

/// A veil in a scene. A scene has at most one: the one painted last.
#[derive(Clone, Debug)]
pub struct PaintVeil {
    /// Its place in the drawing order.
    pub order: DrawOrder,
    /// What it covers.
    pub bounds: Bounds<ScaledPixels>,
    /// What it is cut to.
    pub content_mask: ContentMask<ScaledPixels>,
    /// The standard deviation of the blur.
    pub blur: ScaledPixels,
    /// Laid over the smeared picture.
    pub tint: Hsla,
    /// From 0 (nothing changes) to 1.
    pub opacity: f32,
    /// What stays as it was painted.
    pub clear: Rc<[ScaledClearArea]>,
}

/// A [`ClearArea`] in device pixels.
#[derive(Clone, Copy, Debug)]
pub struct ScaledClearArea {
    /// Where it is in the window.
    pub bounds: Bounds<ScaledPixels>,
    /// How round its corners are.
    pub corner_radii: Corners<ScaledPixels>,
}

/// The largest standard deviation the shaders blur with, in device pixels: they read three times as many pixels to
/// each side.
const MAX_BLUR: f32 = 16.;

/// What the shaders of every renderer read of a veil. Rectangles are the left, top, right and bottom edge in device
/// pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct VeilValues {
    /// What the veil covers.
    pub covered: [f32; 4],
    /// Straight red, green, blue and alpha.
    pub tint: [f32; 4],
    /// The size of the window's picture.
    pub window_size: [f32; 2],
    /// The standard deviation of the blur.
    pub blur: f32,
    /// How much of the veil shows, from 0 to 1.
    pub opacity: f32,
}

/// What the shaders read of an area that a veil leaves clear.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct VeilClearing {
    /// The left, top, right and bottom edge in device pixels.
    pub edges: [f32; 4],
    /// The radii of the top left, top right, bottom right and bottom left corner.
    pub corner_radii: [f32; 4],
}

fn edges(bounds: Bounds<ScaledPixels>) -> [f32; 4] {
    let (start, end) = (bounds.origin, bounds.bottom_right());
    [start.x.0, start.y.0, end.x.0, end.y.0]
}

impl PaintVeil {
    /// What the shaders read of the veil in a window of `window_size`.
    pub fn values(&self, window_size: Size<DevicePixels>) -> VeilValues {
        let tint = Rgba::from(self.tint);
        VeilValues {
            covered: edges(self.bounds.intersect(&self.content_mask.bounds)),
            tint: [tint.r, tint.g, tint.b, tint.a],
            window_size: [window_size.width.0 as f32, window_size.height.0 as f32],
            blur: self.blur.0.clamp(0., MAX_BLUR),
            opacity: self.opacity,
        }
    }

    /// The areas the veil leaves clear.
    pub fn clearings(&self) -> Vec<VeilClearing> {
        self.clear
            .iter()
            .map(|area| VeilClearing {
                edges: edges(area.bounds),
                corner_radii: [
                    area.corner_radii.top_left.0,
                    area.corner_radii.top_right.0,
                    area.corner_radii.bottom_right.0,
                    area.corner_radii.bottom_left.0,
                ],
            })
            .collect()
    }
}

impl From<PaintVeil> for Primitive {
    fn from(veil: PaintVeil) -> Self {
        Primitive::Veil(veil)
    }
}

impl Scene {
    /// How many of the finished scene's quads lie beneath its veil: all without one. A renderer draws them, and all
    /// batches up to [`super::PrimitiveBatch::Veil`], before the veil, and nothing that lies over it, not even its
    /// opaque quads, as the veil would smear them into the picture beneath.
    pub fn quads_beneath_veil(&self) -> usize {
        self.veil.as_ref().map_or(self.quads.len(), |veil| {
            self.quads.partition_point(|quad| quad.order <= veil.order)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PrimitiveBatch, Quad, hsla, point, size};

    fn bounds(side: f32) -> Bounds<ScaledPixels> {
        Bounds {
            origin: point(ScaledPixels(0.), ScaledPixels(0.)),
            size: size(ScaledPixels(side), ScaledPixels(side)),
        }
    }

    fn quad(side: f32) -> Quad {
        Quad {
            bounds: bounds(side),
            content_mask: ContentMask {
                bounds: bounds(100.),
            },
            background: hsla(0., 1., 0.5, 1.).into(),
            ..Default::default()
        }
    }

    fn veil() -> PaintVeil {
        PaintVeil {
            order: 0,
            bounds: bounds(100.),
            content_mask: ContentMask {
                bounds: bounds(100.),
            },
            blur: ScaledPixels(2.),
            tint: hsla(0., 0., 1., 0.2),
            opacity: 1.,
            clear: Rc::new([]),
        }
    }

    #[test]
    fn a_veil_is_drawn_between_what_was_painted_before_and_after_it() {
        // A layer draws by kind, but not across a veil in it.
        for in_layer in [false, true] {
            let mut scene = Scene::default();
            if in_layer {
                scene.push_layer();
            }
            scene.insert_primitive(quad(50.));
            scene.insert_primitive(quad(40.));
            scene.insert_primitive(veil());
            scene.insert_primitive(quad(30.));
            if in_layer {
                scene.pop_layer();
            }
            scene.finish();
            assert_eq!(scene.quads_beneath_veil(), 2);
            let mut quads = 0;
            for batch in scene.batches() {
                match batch {
                    PrimitiveBatch::Quads(range) => quads = range.end,
                    PrimitiveBatch::Veil => assert_eq!(quads, 2),
                    other => panic!("unexpected {}", other.label()),
                }
            }
            assert_eq!(quads, 3);
        }
    }
}

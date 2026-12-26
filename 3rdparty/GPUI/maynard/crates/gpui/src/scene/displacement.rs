//! maynard: moving and fading what was already painted. A scene can displace the primitives inserted into it, so
//! that something is drawn beside the place where it was laid out and where it answers the pointer.

use super::{
    PaintOperation, PaintedPath, PathPaint, Primitive, ScaledClearArea, Scene, SpriteAnimationId,
};
use crate::{ContentMask, Point, ScaledPixels};
use std::{mem, ops::Range, rc::Rc};

/// How far primitives are drawn from where they were painted, and what they are cut to there.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Displacement {
    pub(super) offset: Point<ScaledPixels>,
    clip: ContentMask<ScaledPixels>,
}

impl Displacement {
    /// Moves by `offset`, which is in whole device pixels so that glyphs stay sharp.
    pub(crate) fn new(offset: Point<ScaledPixels>, clip: ContentMask<ScaledPixels>) -> Self {
        Self { offset, clip }
    }

    /// This displacement within something that `outer` displaces as a whole.
    fn within(self, outer: Self) -> Self {
        Self {
            offset: self.offset + outer.offset,
            clip: outer.moved(self.clip),
        }
    }

    fn moved(&self, mut mask: ContentMask<ScaledPixels>) -> ContentMask<ScaledPixels> {
        mask.bounds.origin = mask.bounds.origin + self.offset;
        ContentMask {
            bounds: mask.bounds.intersect(&self.clip.bounds),
        }
    }
}

impl Primitive {
    pub(super) fn displaced(mut self, by: &Displacement) -> Self {
        let offset = by.offset;
        match &mut self {
            Self::Shadow(shadow) => {
                shadow.bounds.origin = shadow.bounds.origin + offset;
                shadow.shape_bounds.origin = shadow.shape_bounds.origin + offset;
                shadow.content_mask = by.moved(shadow.content_mask);
            }
            Self::Quad(quad) => {
                quad.bounds.origin = quad.bounds.origin + offset;
                quad.content_mask = by.moved(quad.content_mask);
            }
            Self::Path(path) => {
                *path = PaintedPath {
                    order: path.order,
                    bounds: path.bounds + offset,
                    tiles: Rc::new(path.tiles.displaced(offset)),
                    paint: PathPaint {
                        bounds: path.paint.bounds + offset,
                        content_mask: by.moved(path.paint.content_mask),
                        ..path.paint
                    },
                };
            }
            Self::Underline(underline) => {
                underline.bounds.origin = underline.bounds.origin + offset;
                underline.content_mask = by.moved(underline.content_mask);
            }
            // A sprite may be turned around a point of the window, so it is moved after that.
            Self::MonochromeSprite(sprite) => {
                sprite.transformation.translation[0] += offset.x.0;
                sprite.transformation.translation[1] += offset.y.0;
                sprite.content_mask = by.moved(sprite.content_mask);
            }
            Self::SubpixelSprite(sprite) => {
                sprite.transformation.translation[0] += offset.x.0;
                sprite.transformation.translation[1] += offset.y.0;
                sprite.content_mask = by.moved(sprite.content_mask);
            }
            Self::PolychromeSprite(sprite) => {
                sprite.bounds.origin = sprite.bounds.origin + offset;
                sprite.content_mask = by.moved(sprite.content_mask);
            }
            Self::Surface(surface) => {
                surface.bounds.origin = surface.bounds.origin + offset;
                surface.content_mask = by.moved(surface.content_mask);
            }
            Self::NativeView(view) => {
                view.bounds.origin = view.bounds.origin + offset;
                view.content_mask = by.moved(view.content_mask);
            }
            Self::Space(space) => {
                space.bounds.origin = space.bounds.origin + offset;
                space.content_mask = by.moved(space.content_mask);
            }
            Self::Veil(veil) => {
                veil.bounds.origin = veil.bounds.origin + offset;
                veil.content_mask = by.moved(veil.content_mask);
                veil.clear = veil
                    .clear
                    .iter()
                    .map(|area| ScaledClearArea {
                        bounds: area.bounds + offset,
                        ..*area
                    })
                    .collect();
            }
        }
        self
    }

    /// The primitive as it can be drawn again in later frames, without a motion of its own. `None` for what belongs to
    /// the frame it was painted in: surfaces, native views, veils and spaces with elements on their sheets.
    fn kept(&self) -> Option<Self> {
        match self {
            Self::Surface(_) | Self::NativeView(_) | Self::Veil(_) => None,
            Self::MonochromeSprite(sprite) => {
                let mut sprite = *sprite;
                sprite.animation = SpriteAnimationId::NONE;
                Some(sprite.into())
            }
            Self::Space(space) if !space.sheets.is_empty() => None,
            Self::Shadow(_)
            | Self::Quad(_)
            | Self::Path(_)
            | Self::Underline(_)
            | Self::SubpixelSprite(_)
            | Self::PolychromeSprite(_)
            | Self::Space(_) => Some(self.clone()),
        }
    }

    fn faded(mut self, opacity: f32) -> Self {
        match &mut self {
            Self::Shadow(shadow) => shadow.color = shadow.color.opacity(opacity),
            Self::Quad(quad) => {
                quad.background = quad.background.opacity(opacity);
                quad.border_color = quad.border_color.opacity(opacity);
            }
            Self::Path(path) => path.paint.color = path.paint.color.opacity(opacity),
            Self::Underline(underline) => underline.color = underline.color.opacity(opacity),
            Self::MonochromeSprite(sprite) => sprite.color = sprite.color.opacity(opacity),
            Self::SubpixelSprite(sprite) => sprite.color = sprite.color.opacity(opacity),
            Self::PolychromeSprite(sprite) => sprite.opacity *= opacity,
            Self::Space(space) => space.opacity *= opacity,
            Self::Veil(veil) => veil.opacity *= opacity,
            Self::Surface(_) | Self::NativeView(_) => {}
        }
        self
    }
}

/// Paint operations kept from a finished frame.
#[derive(Clone)]
pub(crate) struct KeptOperations(Vec<PaintOperation>);

impl Scene {
    /// Runs `f` on this scene with everything it inserts displaced; calls nest.
    pub(crate) fn begin_displacement(
        &mut self,
        displacement: Displacement,
    ) -> Option<Displacement> {
        let displacement = match self.displacement {
            Some(outer) => displacement.within(outer),
            None => displacement,
        };
        mem::replace(&mut self.displacement, Some(displacement))
    }

    /// Ends the displacement whose beginning returned `previous`.
    pub(crate) fn end_displacement(&mut self, previous: Option<Displacement>) {
        self.displacement = previous;
    }

    /// The operations in `range`, to be painted again after this scene is gone.
    pub(crate) fn keep(&self, range: Range<usize>) -> KeptOperations {
        let kept = self.paint_operations[range].iter().filter_map(|operation| {
            Some(match operation {
                PaintOperation::Primitive(primitive) => {
                    PaintOperation::Primitive(primitive.kept()?)
                }
                PaintOperation::StartLayer(_) => PaintOperation::StartLayer(None),
                PaintOperation::EndLayer => PaintOperation::EndLayer,
            })
        });
        KeptOperations(kept.collect())
    }

    /// Paints `kept` again, multiplied by `opacity`.
    pub(crate) fn insert_kept(&mut self, kept: &KeptOperations, opacity: f32) {
        for operation in &kept.0 {
            match operation {
                PaintOperation::Primitive(primitive) => {
                    self.insert_primitive(primitive.clone().faded(opacity));
                }
                PaintOperation::StartLayer(_) => self.push_layer(),
                PaintOperation::EndLayer => self.pop_layer(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Bounds, Quad, hsla, point, size};

    fn bounds(x: f32, width: f32) -> Bounds<ScaledPixels> {
        Bounds {
            origin: point(ScaledPixels(x), ScaledPixels(0.)),
            size: size(ScaledPixels(width), ScaledPixels(10.)),
        }
    }

    fn quad(x: f32) -> Quad {
        Quad {
            bounds: bounds(x, 10.),
            content_mask: ContentMask {
                bounds: bounds(0., 100.),
            },
            background: hsla(0., 1., 0.5, 1.).into(),
            ..Default::default()
        }
    }

    fn by(x: f32) -> Displacement {
        let clip = ContentMask {
            bounds: bounds(0., 100.),
        };
        Displacement::new(point(ScaledPixels(x), ScaledPixels(0.)), clip)
    }

    #[test]
    fn displaced_primitives_are_moved_and_cut_to_where_they_may_show() {
        let mut scene = Scene::default();
        let previous = scene.begin_displacement(by(20.));
        scene.insert_primitive(quad(0.));
        scene.insert_primitive(quad(90.));
        let outer = scene.begin_displacement(by(5.));
        scene.insert_primitive(quad(0.));
        scene.end_displacement(outer);
        scene.end_displacement(previous);
        scene.insert_primitive(quad(0.));

        let quads: Vec<_> = scene.quads.iter().map(|quad| quad.bounds).collect();
        assert_eq!(quads, [bounds(20., 10.), bounds(25., 10.), bounds(0., 10.)]);
        assert_eq!(scene.quads[0].content_mask.bounds, bounds(20., 80.));
    }

    #[test]
    fn replayed_primitives_are_not_displaced_twice() {
        let mut first = Scene::default();
        let previous = first.begin_displacement(by(20.));
        first.insert_primitive(quad(0.));
        first.end_displacement(previous);

        let mut second = Scene::default();
        let previous = second.begin_displacement(by(20.));
        second.replay(0..first.len(), &first);
        second.end_displacement(previous);
        assert_eq!(second.quads[0].bounds, bounds(20., 10.));
    }

    #[test]
    fn kept_operations_fade_when_painted_again() {
        let mut first = Scene::default();
        first.push_layer();
        first.insert_primitive(quad(0.));
        first.pop_layer();
        let kept = first.keep(0..first.len());
        first.clear();

        let mut second = Scene::default();
        second.insert_kept(&kept, 0.5);
        second.finish();
        let color = second.quads[0].background.as_solid();
        assert_eq!(color, Some(hsla(0., 1., 0.5, 0.5)));
    }
}

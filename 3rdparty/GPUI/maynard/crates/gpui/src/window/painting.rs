//! maynard: a part of a window's picture, kept after its frame, so that what is gone can leave the window in motion
//! while something else takes its place.

use crate::{
    Bounds, Pixels, Point, ScaledPixels, Window,
    scene::{Displacement, KeptOperations, PaintVeil, ScaledClearArea, Veil},
    window::image_atlas::ImageTileKey,
};
use std::ops::Range;

/// Where a frame holds what was painted by one call of [`Window::capture_painted`].
#[derive(Clone, Debug)]
pub struct PaintedPart {
    frame: u64,
    scene: Range<usize>,
    images: Range<usize>,
}

/// What was painted in a part of a window, kept to be painted again. It is a picture only: it answers no input.
/// Surfaces, native views, veils and spaces with elements on their sheets are not part of it.
#[derive(Clone)]
pub struct Painting {
    operations: KeptOperations,
    images: Vec<ImageTileKey>,
    scale_factor: f32,
    atlas_generation: u64,
}

impl Window {
    /// Runs `paint` and says where the frame holds what it painted, for [`Self::keep_painting`] in the next frame;
    /// `None` on a sheet, which has a picture of its own.
    ///
    /// This method should only be called as part of the paint phase of element drawing.
    pub fn capture_painted<R>(
        &mut self,
        paint: impl FnOnce(&mut Self) -> R,
    ) -> (R, Option<PaintedPart>) {
        self.invalidator.debug_assert_paint();
        let (result, range) = self.capture_paint(paint);
        let part = self.sheet.is_none().then(|| PaintedPart {
            frame: self.next_frame.generation,
            scene: range.start.scene_index..range.end.scene_index,
            images: range.start.painted_images_index..range.end.painted_images_index,
        });
        (result, part)
    }

    /// Keeps the picture of `part`, or `None` if its frame is not the one on the screen any more.
    pub fn keep_painting(&self, part: &PaintedPart) -> Option<Painting> {
        let frame = &self.rendered_frame;
        (frame.generation == part.frame).then(|| Painting {
            operations: frame.scene.keep(part.scene.clone()),
            images: frame.painted_images[part.images.clone()].to_vec(),
            scale_factor: self.scale_factor,
            atlas_generation: self.atlas_generation,
        })
    }

    /// Paints `painting` where it was, under the opacity, content mask and offset in effect. It has to be painted in
    /// every frame from the one it was kept in, as its images may be dropped otherwise. Paints nothing once its
    /// glyphs are gone, as after a change of the display's scale.
    ///
    /// This method should only be called as part of the paint phase of element drawing.
    pub fn paint_painting(&mut self, painting: &Painting) {
        self.invalidator.debug_assert_paint();
        if painting.scale_factor != self.scale_factor
            || painting.atlas_generation != self.atlas_generation
        {
            return;
        }
        let opacity = self.element_opacity();
        // Cuts it to the content mask in effect.
        self.with_painted_offset(Point::default(), |window| {
            let frame = &mut window.next_frame;
            frame.scene.insert_kept(&painting.operations, opacity);
            frame.painted_images.extend_from_slice(&painting.images);
        });
    }

    /// Lays `veil` over what was painted in `bounds` so far, as strongly as the opacity in effect says; what is
    /// painted after it is not changed. Only the last veil of a frame is drawn. A window without a graphics card
    /// draws it slowly.
    ///
    /// This method should only be called as part of the paint phase of element drawing.
    pub fn paint_veil(&mut self, bounds: Bounds<Pixels>, veil: &Veil) {
        self.invalidator.debug_assert_paint();
        let opacity = self.element_opacity();
        if opacity <= 0. {
            return;
        }
        let scale_factor = self.scale_factor;
        let clear = veil
            .clear
            .iter()
            .map(|area| ScaledClearArea {
                bounds: self.snap_bounds(area.bounds),
                corner_radii: area.corner_radii.scale(scale_factor),
            })
            .collect();
        let veil = PaintVeil {
            order: 0,
            bounds: self.snap_bounds(bounds),
            content_mask: self.snapped_content_mask(),
            blur: veil.blur.scale(scale_factor),
            tint: veil.tint,
            opacity,
            clear,
        };
        self.next_frame.scene.insert_primitive(veil);
    }

    /// Runs `paint` with everything it paints moved by `offset`, rounded to whole device pixels, and cut to the
    /// content mask in effect. Only the picture moves: what `paint` reads of the layout, and where the pointer
    /// reaches it, stays. Calls nest.
    ///
    /// This method should only be called as part of the paint phase of element drawing.
    pub fn with_painted_offset<R>(
        &mut self,
        offset: Point<Pixels>,
        paint: impl FnOnce(&mut Self) -> R,
    ) -> R {
        self.invalidator.debug_assert_paint();
        let scale_factor = self.scale_factor;
        let offset = offset.map(|value| ScaledPixels((f32::from(value) * scale_factor).round()));
        let displacement = Displacement::new(offset, self.snapped_content_mask());
        let previous = self.next_frame.scene.begin_displacement(displacement);
        let result = paint(self);
        self.next_frame.scene.end_displacement(previous);
        result
    }
}

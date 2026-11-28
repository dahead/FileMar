//! Line drawing for icons painted in code (command bar glyphs, navigation arrows, caption buttons): strokes,
//! polylines, rectangles and circles in logical points around a center, so the icons follow the theme's text
//! color and stay sharp at every scale. Use inside a GPUI `canvas` paint callback.

use gpui::{Bounds, Hsla, PathBuilder, Pixels, Point, Window, point, px};
use std::f32::consts::TAU;

/// Paints into a window around a center; a painting tool with its state private.
pub(crate) struct Pen<'a> {
    window: &'a mut Window,
    /// Center of the icon box; all coordinates are offsets from it.
    c: Point<Pixels>,
    color: Hsla,
    /// Stroke width of the lines that do not name their own.
    width: f32,
}

impl<'a> Pen<'a> {
    pub(crate) fn new(window: &'a mut Window, bounds: Bounds<Pixels>, color: impl Into<Hsla>, width: f32) -> Self {
        Pen { window, c: bounds.center(), color: color.into(), width }
    }

    /// Sets the stroke width of the following lines, outlines and circles.
    pub(crate) fn set_width(&mut self, width: f32) {
        self.width = width;
    }

    fn at(&self, x: f32, y: f32) -> Point<Pixels> {
        point(self.c.x + px(x), self.c.y + px(y))
    }

    /// An open polyline through `points` (offsets from the center).
    pub(crate) fn polyline(&mut self, points: &[(f32, f32)]) {
        self.path(points, false, self.width);
    }

    /// A closed outline through `points`.
    pub(crate) fn outline(&mut self, points: &[(f32, f32)]) {
        self.path(points, true, self.width);
    }

    pub(crate) fn line(&mut self, a: (f32, f32), b: (f32, f32)) {
        self.path(&[a, b], false, self.width);
    }

    /// A line with its own width.
    pub(crate) fn thick_line(&mut self, a: (f32, f32), b: (f32, f32), width: f32) {
        self.path(&[a, b], false, width);
    }

    fn path(&mut self, points: &[(f32, f32)], closed: bool, width: f32) {
        let Some((&first, rest)) = points.split_first() else { return };
        let mut builder = PathBuilder::stroke(px(width));
        builder.move_to(self.at(first.0, first.1));
        for &(x, y) in rest {
            builder.line_to(self.at(x, y));
        }
        if closed {
            builder.close();
        }
        if let Ok(path) = builder.build() {
            self.window.paint_path(path, self.color);
        }
    }

    /// A filled polygon (convex or star-shaped around its center).
    pub(crate) fn fill(&mut self, points: &[(f32, f32)]) {
        let Some((&first, rest)) = points.split_first() else { return };
        let mut builder = PathBuilder::fill();
        builder.move_to(self.at(first.0, first.1));
        for &(x, y) in rest {
            builder.line_to(self.at(x, y));
        }
        builder.close();
        if let Ok(path) = builder.build() {
            self.window.paint_path(path, self.color);
        }
    }

    /// Rectangle outline centered at (`cx`, `cy`) with size `w` × `h` (corners are square at icon sizes).
    pub(crate) fn rect(&mut self, cx: f32, cy: f32, w: f32, h: f32) {
        let (l, t, r, b) = (cx - w / 2.0, cy - h / 2.0, cx + w / 2.0, cy + h / 2.0);
        self.outline(&[(l, t), (r, t), (r, b), (l, b)]);
    }

    pub(crate) fn fill_rect(&mut self, cx: f32, cy: f32, w: f32, h: f32) {
        let (l, t, r, b) = (cx - w / 2.0, cy - h / 2.0, cx + w / 2.0, cy + h / 2.0);
        self.fill(&[(l, t), (r, t), (r, b), (l, b)]);
    }

    fn circle_points(cx: f32, cy: f32, r: f32) -> Vec<(f32, f32)> {
        let n = 24;
        (0..n).map(|i| i as f32 * TAU / n as f32).map(|a| (cx + a.cos() * r, cy + a.sin() * r)).collect()
    }

    pub(crate) fn circle(&mut self, cx: f32, cy: f32, r: f32) {
        self.outline(&Self::circle_points(cx, cy, r));
    }

    pub(crate) fn fill_circle(&mut self, cx: f32, cy: f32, r: f32) {
        self.fill(&Self::circle_points(cx, cy, r));
    }
}

/// An element of `size` × `size` points that paints with a [`Pen`] centered in it.
pub(crate) fn icon(size: f32, color: impl Into<Hsla>, draw: impl FnOnce(&mut Pen) + 'static) -> impl gpui::IntoElement {
    use gpui::Styled as _;
    let color = color.into();
    gpui::canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let mut pen = Pen::new(window, bounds, color, 1.3);
            draw(&mut pen);
        },
    )
    .size(px(size))
    .flex_none()
}

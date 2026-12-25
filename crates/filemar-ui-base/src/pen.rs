//! Line drawing for icons painted in code (command bar glyphs, navigation arrows, caption buttons): strokes,
//! polylines, rectangles and circles in logical points around a center, so the icons follow the theme's text
//! color and stay sharp at every scale. Use inside a GPUI `canvas` paint callback.

use gpui::{Bounds, Hsla, PathBuilder, Pixels, Point, Window, point, px};
use std::f32::consts::TAU;

/// Paints into a window around a center; a painting tool with its state private.
pub struct Pen<'a> {
    window: &'a mut Window,
    /// Center of the icon box; all coordinates are offsets from it.
    c: Point<Pixels>,
    color: Hsla,
    /// Stroke width of the lines that do not name their own.
    width: f32,
    /// How many points one of the drawing is wide.
    scale: f32,
    /// Upright and level lines move onto whole pixels of the screen (icons, which stand still).
    crisp: bool,
}

/// The middle of the screen pixel that `at` lies in.
pub fn pixel_center(at: Point<Pixels>, pixels: f32) -> Point<Pixels> {
    at.map(|v| px(((f32::from(v) * pixels).floor() + 0.5) / pixels))
}

impl<'a> Pen<'a> {
    pub fn new(window: &'a mut Window, bounds: Bounds<Pixels>, color: impl Into<Hsla>, width: f32) -> Self {
        Pen { window, c: bounds.center(), color: color.into(), width, scale: 1.0, crisp: false }
    }

    /// Draws everything that follows, line widths included, `scale` times as large.
    pub fn set_scale(&mut self, scale: f32) {
        self.scale = scale;
    }

    /// Moves the center into the middle of its screen pixel, for icons with a line through it.
    pub fn center_on_pixel(&mut self) {
        self.c = pixel_center(self.c, self.window.scale_factor());
    }

    /// `v` moved so that a line `width` wide along it fills whole pixels of the screen.
    fn on_grid(&self, v: Pixels, width: f32) -> Pixels {
        let pixels = self.window.scale_factor();
        let v = f32::from(v) * pixels;
        let odd = (width * self.scale * pixels).round().max(1.0) % 2.0 == 1.0;
        px(if odd { v.floor() + 0.5 } else { v.round() } / pixels)
    }

    /// `points` on the screen; in a crisp drawing the ends of upright and level lines are on the pixel grid.
    fn placed(&self, points: &[(f32, f32)], closed: bool, width: f32) -> Vec<Point<Pixels>> {
        let mut placed: Vec<Point<Pixels>> = points.iter().map(|&(x, y)| self.at(x, y)).collect();
        if !self.crisp {
            return placed;
        }
        let count = points.len();
        for from in 0..if closed { count } else { count - 1 } {
            let to = (from + 1) % count;
            for end in [from, to] {
                if points[from].0 == points[to].0 {
                    placed[end].x = self.on_grid(self.at(points[end].0, 0.0).x, width);
                }
                if points[from].1 == points[to].1 {
                    placed[end].y = self.on_grid(self.at(0.0, points[end].1).y, width);
                }
            }
        }
        placed
    }

    /// Sets the stroke width of the following lines, outlines and circles.
    pub fn set_width(&mut self, width: f32) {
        self.width = width;
    }

    fn at(&self, x: f32, y: f32) -> Point<Pixels> {
        point(self.c.x + px(x * self.scale), self.c.y + px(y * self.scale))
    }

    /// An open polyline through `points` (offsets from the center).
    pub fn polyline(&mut self, points: &[(f32, f32)]) {
        self.path(points, false, self.width);
    }

    /// A closed outline through `points`.
    pub fn outline(&mut self, points: &[(f32, f32)]) {
        self.path(points, true, self.width);
    }

    pub fn line(&mut self, a: (f32, f32), b: (f32, f32)) {
        self.path(&[a, b], false, self.width);
    }

    /// A line with its own width.
    pub fn thick_line(&mut self, a: (f32, f32), b: (f32, f32), width: f32) {
        self.path(&[a, b], false, width);
    }

    fn path(&mut self, points: &[(f32, f32)], closed: bool, width: f32) {
        if points.is_empty() {
            return;
        }
        let points = self.placed(points, closed, width);
        let mut builder = PathBuilder::stroke(px(width * self.scale));
        builder.move_to(points[0]);
        for &point in &points[1..] {
            builder.line_to(point);
        }
        if closed {
            builder.close();
        }
        if let Ok(path) = builder.build() {
            self.window.paint_path(path, self.color);
        }
    }

    /// A filled polygon (convex or star-shaped around its center).
    pub fn fill(&mut self, points: &[(f32, f32)]) {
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
    pub fn rect(&mut self, cx: f32, cy: f32, w: f32, h: f32) {
        let (l, t, r, b) = (cx - w / 2.0, cy - h / 2.0, cx + w / 2.0, cy + h / 2.0);
        self.outline(&[(l, t), (r, t), (r, b), (l, b)]);
    }

    pub fn fill_rect(&mut self, cx: f32, cy: f32, w: f32, h: f32) {
        let (l, t, r, b) = (cx - w / 2.0, cy - h / 2.0, cx + w / 2.0, cy + h / 2.0);
        self.fill(&[(l, t), (r, t), (r, b), (l, b)]);
    }

    fn circle_points(cx: f32, cy: f32, r: f32) -> Vec<(f32, f32)> {
        let n = 24;
        (0..n).map(|i| i as f32 * TAU / n as f32).map(|a| (cx + a.cos() * r, cy + a.sin() * r)).collect()
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32) {
        self.outline(&Self::circle_points(cx, cy, r));
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, r: f32) {
        self.fill(&Self::circle_points(cx, cy, r));
    }
}

/// An element of `size` × `size` points that paints with a [`Pen`] centered in it.
pub fn icon(size: f32, color: impl Into<Hsla>, draw: impl FnOnce(&mut Pen) + 'static) -> impl gpui::IntoElement {
    icon_with(size, color, 1.3, draw)
}

/// [`icon`] in lines of `width` points.
pub fn icon_with(
    size: f32,
    color: impl Into<Hsla>,
    width: f32,
    draw: impl FnOnce(&mut Pen) + 'static,
) -> impl gpui::IntoElement {
    use gpui::Styled as _;
    let color = color.into();
    gpui::canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let mut pen = Pen { crisp: true, ..Pen::new(window, bounds, color, width) };
            draw(&mut pen);
        },
    )
    .size(px(size))
    .flex_none()
}

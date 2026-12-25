//! Small line glyphs of the window frame (caption buttons, tab close, navigation arrows, chevrons) and a folder
//! icon, drawn as paths so they stay sharp at every scale. Sizes are in points around the element's center.

use filemar_core::folder_colors::Rgb;
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::theme::Palette;
use filemar_ui_base::theme::look::{ArrowForm, Bevel, Part, State};
use gpui::{
    AnyElement, Bounds, IntoElement, ParentElement as _, PathBuilder, Pixels, Point, Rgba, Styled as _, Window, canvas,
    div, point, px,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Glyph {
    Close,
    Plus,
    Minimize,
    Maximize,
    Restore,
    Back,
    Forward,
    Up,
    Refresh,
    /// "⌄": a drop-down.
    Down,
    /// "›": a closed chevron.
    Right,
    /// The same two as solid triangles.
    DownSolid,
    RightSolid,
    /// A small box in the upper left corner of a button's own box: larger, or back.
    ZoomBox,
    /// Two lines across a button's box: folded away.
    FoldBox,
    /// The window's resize grip (three diagonal lines).
    Grip,
}

/// `glyph` in `color`, centered in a `size`×`size` box.
pub(crate) fn glyph(g: Glyph, size: f32, color: Rgba) -> AnyElement {
    if g == Glyph::Minimize {
        // A path with a flat bounding box is not drawn: the bar is a box instead.
        let bar = div().w(px(10.0)).h(px(1.0)).bg(color);
        return div().flex().flex_none().items_center().justify_center().size(px(size)).child(bar).into_any_element();
    }
    // Strokes along the pixel grid blur at half pixels, boxes snap to it.
    if g == Glyph::Maximize || g == Glyph::Restore {
        let frame = || div().absolute().border_color(color);
        let picture = div().relative().size(px(10.0));
        let picture = if g == Glyph::Maximize {
            picture.child(frame().inset_0().border_1())
        } else {
            picture
                .child(frame().left_0().bottom_0().size(px(8.0)).border_1())
                .child(frame().right_0().top_0().size(px(8.0)).border_t_1().border_r_1())
        };
        return div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(size))
            .child(picture)
            .into_any_element();
    }
    if g == Glyph::ZoomBox || g == Glyph::FoldBox {
        return boxed(g == Glyph::ZoomBox, color).into_any_element();
    }
    canvas(|_, _, _| {}, move |bounds, _, window, _| paint(g, bounds, color, window))
        .size(px(size))
        .flex_none()
        .into_any_element()
}

/// Where a small arrow points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way {
    /// Something opens below, or is unfolded.
    Down,
    /// Something is folded, or a path goes on.
    Right,
}

/// A small arrow in the form of the look.
pub(crate) fn arrow(way: Way, size: f32, color: Rgba, p: &Palette) -> AnyElement {
    let glyph_of = match (p.look.sizes().arrows, way) {
        (ArrowForm::Lines, Way::Down) => Glyph::Down,
        (ArrowForm::Lines, Way::Right) => Glyph::Right,
        (ArrowForm::Solid, Way::Down) => Glyph::DownSolid,
        (ArrowForm::Solid, Way::Right) => Glyph::RightSolid,
    };
    glyph(glyph_of, size, color)
}

/// The grip in the corner of a window or dialog, `size` wide: cut into it in the looks that cut lines, else drawn.
pub(crate) fn grip(size: f32, p: &Palette) -> AnyElement {
    let Some(Bevel { light, shade }) = p.surface(Part::Separator, State::Rest).bevel else {
        return glyph(Glyph::Grip, size, p.text_tertiary);
    };
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            /// The lines, how many pixels each climbs, and how far the next one lies to the lower right.
            const LINES: u8 = 3;
            const CLIMB: u8 = 7;
            const STEP: f32 = 2.0;
            let pixel = gpui::size(px(1.0), px(1.0));
            for line in 0..LINES {
                for step in 0..CLIMB {
                    let (line, step) = (f32::from(line) * STEP, f32::from(step));
                    let at = bounds.origin + point(px(1.0 + line + step), px(1.0 + line + f32::from(CLIMB) - step));
                    window.paint_quad(gpui::fill(Bounds::new(at, pixel), light));
                    window.paint_quad(gpui::fill(Bounds::new(at + point(px(1.0), px(0.0)), pixel), shade));
                }
            }
        },
    )
    .size(px(size))
    .flex_none()
    .into_any_element()
}

/// The mark in a window button that is a box itself, from edge to edge of it.
fn boxed(zoom: bool, color: Rgba) -> impl IntoElement {
    let mark = div().absolute().border_color(color);
    div().absolute().inset_0().overflow_hidden().child(if zoom {
        mark.left(px(1.0)).top(px(1.0)).size(px(7.0)).border_1()
    } else {
        mark.left(px(1.0)).right(px(1.0)).top(px(5.0)).h(px(3.0)).border_t_1().border_b_1()
    })
}

/// A folder icon (16×16 design) filled with `color`.
pub(crate) fn folder(size: f32, color: Rgba) -> impl IntoElement {
    canvas(|_, _, _| {}, move |bounds, _, window, _| paint_folder(bounds, color, window)).size(px(size)).flex_none()
}

fn paint(g: Glyph, bounds: Bounds<Pixels>, color: Rgba, window: &mut Window) {
    let c = match g {
        // Their shaft runs through the middle.
        Glyph::Up | Glyph::Back | Glyph::Forward => {
            crate::widgets::pen::pixel_center(bounds.center(), window.scale_factor())
        }
        _ => bounds.center(),
    };
    let at = |x: f32, y: f32| -> Point<Pixels> { point(c.x + px(x), c.y + px(y)) };
    if matches!(g, Glyph::DownSolid | Glyph::RightSolid) {
        /// Rows of whole pixels, each two shorter than the one before.
        const ROWS: u8 = 5;
        let corner = point((c.x - px(4.0)).round(), (c.y - px(4.0)).round());
        for row in 0..ROWS {
            let (row, rows) = (f32::from(row), f32::from(ROWS));
            let length = px(2.0 * (rows - row) - 1.0);
            let (offset, extent) = match g {
                Glyph::RightSolid => (point(px(2.0 + row), px(row)), gpui::size(px(1.0), length)),
                _ => (point(px(row), px(2.0 + row)), gpui::size(length, px(1.0))),
            };
            window.paint_quad(gpui::fill(Bounds::new(corner + offset, extent), color));
        }
        return;
    }
    let width = match g {
        Glyph::Minimize
        | Glyph::Maximize
        | Glyph::Restore
        | Glyph::ZoomBox
        | Glyph::FoldBox
        | Glyph::DownSolid
        | Glyph::RightSolid => return,
        Glyph::Close => 1.0,
        Glyph::Grip => 1.2,
        _ => 1.4,
    };
    let mut b = PathBuilder::stroke(px(width));
    let line = |b: &mut PathBuilder, points: &[(f32, f32)]| {
        b.move_to(at(points[0].0, points[0].1));
        for p in &points[1..] {
            b.line_to(at(p.0, p.1));
        }
    };
    match g {
        Glyph::Close => {
            line(&mut b, &[(-5.0, -5.0), (5.0, 5.0)]);
            line(&mut b, &[(-5.0, 5.0), (5.0, -5.0)]);
        }
        Glyph::Plus => {
            line(&mut b, &[(-6.0, 0.0), (6.0, 0.0)]);
            line(&mut b, &[(0.0, -6.0), (0.0, 6.0)]);
        }
        Glyph::Minimize
        | Glyph::Maximize
        | Glyph::Restore
        | Glyph::ZoomBox
        | Glyph::FoldBox
        | Glyph::DownSolid
        | Glyph::RightSolid => {}
        Glyph::Back | Glyph::Forward => {
            let d = if g == Glyph::Back { -1.0 } else { 1.0 };
            line(&mut b, &[(-6.0 * d, 0.0), (6.0 * d, 0.0)]);
            line(&mut b, &[(1.5 * d, -4.5), (6.0 * d, 0.0), (1.5 * d, 4.5)]);
        }
        Glyph::Up => {
            line(&mut b, &[(0.0, 6.0), (0.0, -6.0)]);
            line(&mut b, &[(-4.5, -1.5), (0.0, -6.0), (4.5, -1.5)]);
        }
        Glyph::Down => line(&mut b, &[(-4.0, -2.0), (0.0, 2.0), (4.0, -2.0)]),
        Glyph::Right => line(&mut b, &[(-1.5, -3.5), (2.0, 0.0), (-1.5, 3.5)]),
        Glyph::Refresh => {
            // A clockwise circle from the right side round to the upper right (315°), then a short straight end
            // and an L-shaped arrowhead pointing down-right: the circle reads as nearly closed, the head as turning.
            let r = 5.0_f32;
            let mut points: Vec<(f32, f32)> = (0..=30)
                .map(|i| {
                    let a = (i as f32 / 30.0 * 315.0).to_radians();
                    (a.cos() * r, a.sin() * r)
                })
                .collect();
            points.push((r, -2.2));
            line(&mut b, &points);
            line(&mut b, &[(r, -r), (r, -2.2), (2.2, -2.2)]);
        }
        Glyph::Grip => {
            for len in [4.0, 8.0] {
                line(&mut b, &[(5.0 - len, 5.0), (5.0, 5.0 - len)]);
            }
        }
    }
    if let Ok(path) = b.build() {
        window.paint_path(path, color);
    }
}

fn paint_folder(bounds: Bounds<Pixels>, color: Rgba, window: &mut Window) {
    let s = f32::from(bounds.size.width) / 16.0;
    let o = bounds.origin;
    let at = |x: f32, y: f32| point(o.x + px(x * s), o.y + px(y * s));
    let mut back = PathBuilder::fill();
    back.add_polygon(&[at(1.0, 3.0), at(6.0, 3.0), at(7.5, 4.5), at(15.0, 4.5), at(15.0, 13.0), at(1.0, 13.0)], true);
    if let Ok(path) = back.build() {
        window.paint_path(path, darker(color));
    }
    let mut front = PathBuilder::fill();
    front.add_polygon(&[at(1.0, 6.0), at(15.0, 6.0), at(15.0, 13.0), at(1.0, 13.0)], true);
    if let Ok(path) = front.build() {
        window.paint_path(path, color);
    }
}

fn darker(c: Rgba) -> Rgba {
    Rgba { r: c.r * 0.8, g: c.g * 0.8, b: c.b * 0.8, a: c.a }
}

/// The default folder color (Explorer's manila yellow).
pub(crate) const FOLDER_RGB: Rgb = Rgb(0xE8, 0xB8, 0x4A);

/// The default folder color, to paint with.
pub(crate) fn folder_color() -> Rgba {
    FOLDER_RGB.to_rgba()
}

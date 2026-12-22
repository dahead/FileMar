//! What stands on a sheet of paper ([`Print`]): a list of marks measured in meters from the sheet's upper left corner,
//! as the room is, painted at any size. A print is made once and painted in every frame.

use filemar_ui_base::color::hex_alpha;
use filemar_ui_base::geom::{Rect, V2, v2};
use gpui::{
    App, Bounds, Font, FontWeight, Hsla, PathBuilder, Pixels, Rgba, ShapedLine, StrikethroughStyle, TextAlign, TextRun,
    Window, fill, point, px, radians,
};
use std::borrow::Cow;
use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::Once;

/// The hand the user writes with.
const HANDWRITING: &str = "Caveat";

/// Loads the handwriting, once for the whole program.
pub(crate) fn load_handwriting(cx: &App) {
    static LOADED: Once = Once::new();
    LOADED.call_once(|| {
        let font = Cow::Borrowed(include_bytes!("../fonts/Caveat.ttf").as_slice());
        // Without it the texts are shown in the font GPUI falls back to.
        let _ = cx.text_system().add_fonts(vec![font]);
    });
}

/// How something is written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Script {
    /// By hand.
    Written,
    /// In the font of the program.
    Printed,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Ink {
    pub(crate) script: Script,
    /// The height of the letters in meters.
    pub(crate) size: f32,
    pub(crate) weight: FontWeight,
    pub(crate) color: Rgba,
}

impl Ink {
    pub(crate) const fn written(size: f32, color: Rgba) -> Ink {
        Ink { script: Script::Written, size, weight: FontWeight::BOLD, color }
    }

    pub(crate) const fn printed(size: f32, color: Rgba) -> Ink {
        Ink { script: Script::Printed, size, weight: FontWeight::SEMIBOLD, color }
    }

    pub(crate) const fn strong(size: f32, color: Rgba) -> Ink {
        Ink { script: Script::Printed, size, weight: FontWeight::BOLD, color }
    }
}

/// Where a line of text lies relative to its place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Side {
    /// It starts there.
    Start,
    Middle,
    /// It ends there.
    End,
}

/// A text of a [`Mark::Flow`].
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Passage {
    pub(crate) text: String,
    pub(crate) ink: Ink,
    /// More lines than this are cut off.
    pub(crate) lines: usize,
    pub(crate) struck: bool,
    /// The space above it.
    pub(crate) gap: f32,
}

#[derive(Clone, Debug, PartialEq)]
enum Mark {
    Fill {
        area: Rect,
        color: Rgba,
    },
    Shape {
        points: Vec<V2>,
        color: Rgba,
    },
    Stroke {
        points: Vec<V2>,
        width: f32,
        color: Rgba,
    },
    Hatch {
        area: Rect,
    },
    /// One line of text with its baseline at `at`.
    Words {
        text: String,
        at: V2,
        side: Side,
        ink: Ink,
        width: f32,
    },
    /// One line of text running upward, its middle at `at`.
    Upward {
        text: String,
        at: V2,
        ink: Ink,
    },
    /// Texts below each other, wrapped at the area's width, as far as it reaches.
    Flow {
        area: Rect,
        passages: Vec<Passage>,
    },
}

/// What stands on a sheet.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Print {
    marks: Vec<Mark>,
}

/// Points a circle is drawn with.
const CIRCLE_POINTS: usize = 28;

impl Print {
    pub(crate) fn fill(&mut self, area: Rect, color: Rgba) {
        self.marks.push(Mark::Fill { area, color });
    }

    pub(crate) fn shape(&mut self, points: Vec<V2>, color: Rgba) {
        self.marks.push(Mark::Shape { points, color });
    }

    pub(crate) fn stroke(&mut self, points: Vec<V2>, width: f32, color: Rgba) {
        self.marks.push(Mark::Stroke { points, width, color });
    }

    pub(crate) fn line(&mut self, from: V2, to: V2, width: f32, color: Rgba) {
        self.stroke(vec![from, to], width, color);
    }

    /// A border inside `area`.
    pub(crate) fn frame(&mut self, area: Rect, width: f32, color: Rgba) {
        let (l, t, r, b) = (area.left(), area.top(), area.right(), area.bottom());
        self.fill(Rect::from_min_max(v2(l, t), v2(r, t + width)), color);
        self.fill(Rect::from_min_max(v2(l, b - width), v2(r, b)), color);
        self.fill(Rect::from_min_max(v2(l, t), v2(l + width, b)), color);
        self.fill(Rect::from_min_max(v2(r - width, t), v2(r, b)), color);
    }

    pub(crate) fn circle(&mut self, middle: V2, radius: f32, width: f32, color: Rgba) {
        self.stroke(arc(middle, radius, 0.0, TAU), width, color);
    }

    /// Slanted lines over `area`: no time for work.
    pub(crate) fn hatch(&mut self, area: Rect) {
        if area.is_positive() {
            self.marks.push(Mark::Hatch { area });
        }
    }

    /// One line of text, cut off where it is wider than `width`.
    pub(crate) fn words(&mut self, text: impl Into<String>, at: V2, side: Side, ink: Ink, width: f32) {
        self.marks.push(Mark::Words { text: text.into(), at, side, ink, width });
    }

    pub(crate) fn upward(&mut self, text: impl Into<String>, at: V2, ink: Ink) {
        self.marks.push(Mark::Upward { text: text.into(), at, ink });
    }

    pub(crate) fn flow(&mut self, area: Rect, passages: Vec<Passage>) {
        self.marks.push(Mark::Flow { area, passages });
    }

    /// Paints the marks in `bounds`, which shows a sheet `width` meters wide.
    pub(crate) fn paint(&self, bounds: Bounds<Pixels>, width: f32, window: &mut Window, cx: &mut App) {
        let page = PrintedPage {
            origin: V2::from_point(bounds.origin),
            scale: f32::from(bounds.size.width) / width,
            printed: window.text_style().font(),
        };
        for mark in &self.marks {
            page.paint(mark, window, cx);
        }
    }
}

/// The points of an arc from the angle `from` to `to` (radians, clockwise from the right).
pub(crate) fn arc(middle: V2, radius: f32, from: f32, to: f32) -> Vec<V2> {
    (0..=CIRCLE_POINTS)
        .map(|i| from + (to - from) * i as f32 / CIRCLE_POINTS as f32)
        .map(|angle| middle + v2(angle.cos(), angle.sin()) * radius)
        .collect()
}

/// A sheet while its print is painted.
struct PrintedPage {
    origin: V2,
    /// Pixels per meter.
    scale: f32,
    printed: Font,
}

impl PrintedPage {
    fn at(&self, place: V2) -> V2 {
        self.origin + place * self.scale
    }

    fn area(&self, area: Rect) -> Rect {
        Rect::from_min_max(self.at(area.min), self.at(area.max))
    }

    fn paint(&self, mark: &Mark, window: &mut Window, cx: &mut App) {
        match mark {
            Mark::Fill { area, color } => window.paint_quad(fill(self.area(*area).bounds(), *color)),
            Mark::Shape { points, color } => self.path(PathBuilder::fill(), points, *color, window),
            Mark::Stroke { points, width, color } => {
                self.path(PathBuilder::stroke(px(width * self.scale)), points, *color, window);
            }
            Mark::Hatch { area } => self.hatch(*area, window),
            Mark::Words { text, at, side, ink, width } => {
                let line = self.fitting(text, *ink, false, width * self.scale, window);
                let long = f32::from(line.width());
                let at = self.at(*at);
                let x = match side {
                    Side::Start => at.x,
                    Side::Middle => at.x - long / 2.0,
                    Side::End => at.x - long,
                };
                paint_line(&line, v2(x, at.y), window, cx);
            }
            Mark::Upward { text, at, ink } => {
                let line = self.shaped(text, *ink, false, window);
                let start = self.at(*at) + v2(0.0, f32::from(line.width()) / 2.0);
                window.with_rotated_text(start.to_point(), radians(-FRAC_PI_2), |window| {
                    paint_line(&line, start, window, cx);
                });
            }
            Mark::Flow { area, passages } => self.flow(self.area(*area), passages, window, cx),
        }
    }

    fn path(&self, mut path: PathBuilder, points: &[V2], color: Rgba, window: &mut Window) {
        let Some((first, rest)) = points.split_first() else { return };
        path.move_to(self.at(*first).to_point());
        for point in rest {
            path.line_to(self.at(*point).to_point());
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    }

    fn hatch(&self, area: Rect, window: &mut Window) {
        const GROUND: Rgba = hex_alpha(0xD9CDB6, 0.4);
        const LINE: Rgba = hex_alpha(0x8A7C66, 0.22);
        const STEP: f32 = 0.009;
        const WIDTH: f32 = 0.0012;
        window.paint_quad(fill(self.area(area).bounds(), GROUND));
        let mut path = PathBuilder::stroke(px(WIDTH * self.scale));
        let (long, high) = (area.width(), area.height());
        for i in 0..((long + high) / STEP) as usize {
            // Where the slanted line crosses the lower edge, measured from the left; it is cut at the sides.
            let foot = i as f32 * STEP - high;
            let (low, up) = ((-foot).max(0.0), high.min(long - foot));
            let point = |rise: f32| self.at(v2(area.left() + foot + rise, area.bottom() - rise)).to_point();
            if up > low {
                path.move_to(point(low));
                path.line_to(point(up));
            }
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, LINE);
        }
    }

    fn shaped(&self, text: &str, ink: Ink, struck: bool, window: &Window) -> ShapedLine {
        const STRIKE: f32 = 0.05;
        let color = Hsla::from(ink.color);
        let size = ink.size * self.scale;
        let font = match ink.script {
            Script::Written => gpui::font(HANDWRITING),
            Script::Printed => self.printed.clone(),
        };
        let run = TextRun {
            len: text.len(),
            font: Font { weight: ink.weight, ..font },
            color,
            background_color: None,
            underline: None,
            strikethrough: struck.then(|| StrikethroughStyle { thickness: px(size * STRIKE), color: Some(color) }),
        };
        window.text_system().shape_line(text.to_owned().into(), px(size), &[run], None)
    }

    /// The text in one line, its end replaced by an ellipsis where it is wider than `width` pixels.
    fn fitting(&self, text: &str, ink: Ink, struck: bool, width: f32, window: &Window) -> ShapedLine {
        let text = text.replace('\n', " ");
        let line = self.shaped(&text, ink, struck, window);
        if f32::from(line.width()) <= width {
            return line;
        }
        let left = width - f32::from(self.shaped("…", ink, struck, window).width());
        let end = line.index_for_x(px(left.max(0.0))).unwrap_or(0);
        self.shaped(&format!("{}…", text[..end].trim_end()), ink, struck, window)
    }

    /// The lines `text` takes when wrapped at `width` pixels, at most `most`.
    fn wrapped(&self, passage: &Passage, width: f32, window: &Window) -> Vec<ShapedLine> {
        let shape = |text: &str| self.fitting(text, passage.ink, passage.struck, width, window);
        let mut lines = Vec::new();
        for paragraph in passage.text.lines() {
            let whole = self.shaped(paragraph, passage.ink, passage.struck, window);
            let x = |index: usize| f32::from(whole.x_for_index(index));
            let mut start = 0;
            let mut end = 0;
            for word in paragraph.split_inclusive(' ') {
                let next = end + word.len();
                if x(end + word.trim_end().len()) - x(start) > width && end > start {
                    if lines.len() + 1 == passage.lines {
                        // The last line takes the rest and is cut off.
                        lines.push(shape(&paragraph[start..]));
                        return lines;
                    }
                    lines.push(shape(paragraph[start..end].trim_end()));
                    start = end;
                }
                end = next;
            }
            lines.push(shape(paragraph[start..].trim_end()));
            if lines.len() == passage.lines {
                break;
            }
        }
        lines
    }

    fn flow(&self, area: Rect, passages: &[Passage], window: &mut Window, cx: &mut App) {
        /// The height of a line, and of it the part above the baseline, in heights of the letters.
        const LINE: f32 = 1.12;
        const RISE: f32 = 0.92;
        let mut top = area.top();
        for passage in passages {
            let size = passage.ink.size * self.scale;
            top += passage.gap * self.scale;
            for line in self.wrapped(passage, area.width(), window) {
                if top + size > area.bottom() {
                    return;
                }
                paint_line(&line, v2(area.left(), top + size * RISE), window, cx);
                top += size * LINE;
            }
        }
    }
}

/// Paints `line` from `at` on its baseline.
fn paint_line(line: &ShapedLine, at: V2, window: &mut Window, cx: &mut App) {
    let origin = point(px(at.x), px(at.y) - line.ascent);
    // A line that cannot be painted leaves its place empty.
    let _ = line.paint(origin, line.ascent + line.descent, TextAlign::Left, None, window, cx);
}

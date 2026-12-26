//! The list's painter: rectangles, lines, circles, images and single-line text on GPUI's scene, in the list's f32
//! geometry. Text is shaped through GPUI's line layout cache keyed by a hash of the text, so a visible cell whose
//! text did not change costs no allocation per frame.

use crate::geom::{Rect, V2};
use crate::page_turn::PageFrame;
use crate::theme::look::Surface;
use gpui::{
    App, BorderStyle, ContentMask, Corners, Font, FontWeight, Hsla, PaintedPart, PathBuilder, Pixels, RenderImage,
    Rgba, ShapedLine, TextAlign, TextRun, Window, point, px, quad,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// Names kept shortened at most; the cache starts over beyond (the visible names come back at once).
const ELIDED_MAX: usize = 4096;

/// A shortened name: the full name (to confirm a cache hit) and its short form (`None`: it fits).
type Elided = (Box<str>, Option<Box<str>>);

thread_local! {
    /// Names shortened in the middle, by a hash of name, width and font, with the full name to confirm the hit.
    /// Shortening measures every character, so it runs once per name and width, not on every frame.
    static ELIDED: RefCell<HashMap<u64, Elided>> = RefCell::new(HashMap::new());
    /// Scratch text for lines put together while painting (a shortened second line).
    static SCRATCH: RefCell<String> = const { RefCell::new(String::new()) };
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Body,
    Small,
    /// Bold names on a map, and a map's bold title.
    Map,
    MapTitle,
}

/// Horizontal anchor of a text position.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub struct Painter<'a> {
    pub window: &'a mut Window,
    pub cx: &'a mut App,
    font: Font,
    body: Pixels,
    small: Pixels,
    line_body: Pixels,
}

impl<'a> Painter<'a> {
    pub fn new(window: &'a mut Window, cx: &'a mut App) -> Self {
        let style = window.text_style();
        let font = style.font();
        let line_body = px(crate::theme::metrics::FONT_BODY * crate::theme::metrics::LINE_LIST);
        Painter {
            window,
            cx,
            font,
            body: px(crate::theme::metrics::FONT_BODY),
            small: px(crate::theme::metrics::FONT_SMALL),
            line_body,
        }
    }

    /// Runs `f` with everything it paints multiplied by `opacity` (0…1), images included.
    pub fn faded<R>(&mut self, opacity: f32, f: impl for<'b> FnOnce(&mut Painter<'b>) -> R) -> R {
        let (font, body, small, line_body) = (self.font.clone(), self.body, self.small, self.line_body);
        let cx = &mut *self.cx;
        let opacity = (opacity < 1.0).then_some(opacity.max(0.0));
        self.window.with_element_opacity(opacity, |window| f(&mut Painter { window, cx, font, body, small, line_body }))
    }

    /// Paints a page with `f` as `frame` shows it; tells where the window holds it.
    pub fn paged<R>(
        &mut self,
        frame: PageFrame,
        f: impl for<'b> FnOnce(&mut Painter<'b>) -> R,
    ) -> (R, Option<PaintedPart>) {
        let (font, body, small, line_body) = (self.font.clone(), self.body, self.small, self.line_body);
        let cx = &mut *self.cx;
        frame.paint(self.window, |window| f(&mut Painter { window, cx, font, body, small, line_body }))
    }

    fn font_size(&self, size: Size) -> Pixels {
        match size {
            Size::Body => self.body,
            Size::Small => self.small,
            Size::Map => px(crate::theme::metrics::FONT_MAP),
            Size::MapTitle => px(crate::theme::metrics::FONT_MAP_TITLE),
        }
    }

    /// The font of `size`: the UI font, bold for the map sizes and banners.
    fn font_of(&self, size: Size) -> Font {
        match size {
            Size::Map | Size::MapTitle => Font { weight: FontWeight::BOLD, ..self.font.clone() },
            Size::Body | Size::Small => self.font.clone(),
        }
    }

    pub fn line_height(&self, size: Size) -> f32 {
        match size {
            Size::Body => f32::from(self.line_body),
            _ => f32::from(self.font_size(size)) * crate::theme::metrics::LINE_LIST,
        }
    }

    /// Runs `f` with painting limited to `clip` (intersected with the current clip).
    pub fn clipped<R>(&mut self, clip: Rect, f: impl for<'b> FnOnce(&mut Painter<'b>) -> R) -> R {
        let mask = ContentMask { bounds: clip.bounds() };
        let (font, body, small, line_body) = (self.font.clone(), self.body, self.small, self.line_body);
        let cx = &mut *self.cx;
        self.window.with_content_mask(Some(mask), |window| f(&mut Painter { window, cx, font, body, small, line_body }))
    }

    pub fn rect(&mut self, r: Rect, radius: f32, color: Rgba) {
        let q = quad(r.bounds(), px(radius), color, px(0.0), gpui::transparent_black(), BorderStyle::Solid);
        self.window.paint_quad(q);
    }

    /// `r` wearing `surface`, with a border of `border` points.
    pub fn surface(&mut self, r: Rect, surface: &Surface, border: f32) {
        surface.paint(r.bounds(), 0.0, border, self.window, self.cx);
    }

    /// Asks for the next frame of an animation.
    pub fn request_frame(&mut self) {
        crate::anim::request_frame(self.window, self.cx);
    }

    /// The scroll bar `bar`.
    pub fn channel_bar(&mut self, bar: &crate::scroll_bar::ChannelBar, p: &crate::theme::Palette) {
        bar.paint(p, self.window, self.cx);
    }

    /// `r` filled with a linear gradient from `from` to `to` in direction `angle` (degrees, 0 up, 90 right, 180
    /// down, 270 left).
    pub fn gradient(&mut self, r: Rect, angle: f32, from: Rgba, to: Rgba) {
        let fill = gpui::linear_gradient(angle, gpui::linear_color_stop(from, 0.0), gpui::linear_color_stop(to, 1.0));
        let q = quad(r.bounds(), px(0.0), fill, px(0.0), gpui::transparent_black(), BorderStyle::Solid);
        self.window.paint_quad(q);
    }

    /// A border of `width` inside `r`.
    pub fn stroke(&mut self, r: Rect, radius: f32, width: f32, color: Rgba) {
        let q = quad(r.bounds(), px(radius), gpui::transparent_black(), px(width), color, BorderStyle::Solid);
        self.window.paint_quad(q);
    }

    /// `r` filled with `fill` and a border of `width` in `border` inside it, as one quad.
    pub fn outlined(&mut self, r: Rect, radius: f32, fill: Rgba, width: f32, border: Rgba) {
        let q = quad(r.bounds(), px(radius), fill, px(width), border, BorderStyle::Solid);
        self.window.paint_quad(q);
    }

    pub fn circle_filled(&mut self, c: V2, radius: f32, color: Rgba) {
        let r = Rect::from_center_size(c, crate::geom::v2(radius * 2.0, radius * 2.0));
        self.rect(r, radius, color);
    }

    pub fn circle_stroke(&mut self, c: V2, radius: f32, width: f32, color: Rgba) {
        let r = Rect::from_center_size(c, crate::geom::v2(radius * 2.0, radius * 2.0));
        self.stroke(r, radius, width, color);
    }

    /// The polygon through `points`, filled.
    pub fn polygon(&mut self, points: &[V2], color: Rgba) {
        let mut b = PathBuilder::fill();
        for (i, p) in points.iter().enumerate() {
            if i == 0 {
                b.move_to(p.to_point());
            } else {
                b.line_to(p.to_point());
            }
        }
        b.close();
        if let Ok(path) = b.build() {
            self.window.paint_path(path, color);
        }
    }

    /// A polyline through `points`.
    pub fn polyline(&mut self, points: &[V2], width: f32, color: Rgba) {
        let mut b = PathBuilder::stroke(px(width));
        for (i, p) in points.iter().enumerate() {
            if i == 0 {
                b.move_to(p.to_point());
            } else {
                b.line_to(p.to_point());
            }
        }
        if let Ok(path) = b.build() {
            self.window.paint_path(path, color);
        }
    }

    pub fn image(&mut self, r: Rect, image: &Arc<RenderImage>) {
        let b = r.bounds();
        let _ = self.window.paint_image(b, b, Corners::default(), image.clone(), 0, false);
    }

    /// `text` shaped at `size` (GPUI caches the layout by its content).
    pub fn shape(&mut self, text: &str, size: Size, color: Rgba) -> ShapedLine {
        let run = TextRun {
            len: text.len(),
            font: self.font_of(size),
            color: Hsla::from(color),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let font_size = self.font_size(size);
        self.window.text_system().shape_line(gpui::SharedString::from(text.to_owned()), font_size, &[run], None)
    }

    /// Width of `c` at `size` (middle ellipsis).
    pub fn glyph_width(&self, c: char, size: Size) -> f32 {
        let ts = self.window.text_system();
        let id = ts.resolve_font(&self.font_of(size));
        ts.advance(id, self.font_size(size), c).map_or(0.0, |s| f32::from(s.width))
    }

    /// Paints a shaped line with its left edge at `x` and vertically centered on `y`.
    pub fn line(&mut self, line: &ShapedLine, x: f32, y: f32, size: Size) {
        let h = self.line_height(size);
        let origin = point(px(x), px(y - h / 2.0));
        let _ = line.paint(origin, px(h), TextAlign::Left, None, self.window, self.cx);
    }

    /// Paints a shaped line running upward from `bottom`, centered on the vertical line at `x` (a book's spine).
    pub fn line_up(&mut self, line: &ShapedLine, x: f32, bottom: f32, size: Size) {
        let h = self.line_height(size);
        let cx = &mut *self.cx;
        let turn = gpui::radians(-std::f32::consts::FRAC_PI_2);
        self.window.with_rotated_text(point(px(x), px(bottom)), turn, |window| {
            let _ = line.paint(point(px(x), px(bottom - h / 2.0)), px(h), TextAlign::Left, None, window, cx);
        });
    }

    /// `text` broken between its words into lines no wider than `max`; a word wider than that has a line of its own.
    pub fn wrap<'t>(&self, text: &'t str, size: Size, max: f32) -> Vec<&'t str> {
        let width = |line: &str| line.chars().map(|c| self.glyph_width(c, size)).sum::<f32>();
        let (mut lines, mut start, mut end) = (Vec::new(), 0, 0);
        for (space, _) in text.match_indices(' ').chain([(text.len(), "")]) {
            if end > start && width(&text[start..space]) > max {
                lines.push(&text[start..end]);
                start = end + 1;
            }
            end = space;
        }
        lines.push(&text[start..]);
        lines
    }

    /// Paints `text` anchored at `pos` (vertically centered); returns its width.
    pub fn text(&mut self, pos: V2, align: Align, text: &str, size: Size, color: Rgba) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let line = self.shape(text, size, color);
        let w = f32::from(line.width());
        let x = match align {
            Align::Left => pos.x,
            Align::Center => pos.x - w / 2.0,
            Align::Right => pos.x - w,
        };
        self.line(&line, x, pos.y, size);
        w
    }

    /// Paints `text` from `pos` (vertically centered), ending in "…" where it would reach beyond `right`.
    pub fn text_up_to(&mut self, pos: V2, right: f32, text: &str, size: Size, color: Rgba) {
        let line = self.shape(text, size, color);
        let room = right - pos.x;
        if f32::from(line.width()) <= room {
            return self.line(&line, pos.x, pos.y, size);
        }
        let room = (room - self.glyph_width('…', size)).max(0.0);
        let cut = line.index_for_x(px(room)).unwrap_or(0);
        let cut = (0..=cut).rev().find(|&i| text.is_char_boundary(i)).unwrap_or(0);
        let line = self.shape_with_ellipsis(text[..cut].trim_end(), size, color);
        self.line(&line, pos.x, pos.y, size);
    }

    /// The name shaped for `max` width, shortened in the middle if needed; the flag says whether it was shortened.
    pub fn name_line(&mut self, name: &str, color: Rgba, max: f32) -> (ShapedLine, bool) {
        self.name_line_in(name, Size::Body, color, max)
    }

    /// [`Painter::name_line`] at `size`.
    pub fn name_line_in(&mut self, name: &str, size: Size, color: Rgba, max: f32) -> (ShapedLine, bool) {
        let full = self.shape(name, size, color);
        if f32::from(full.width()) <= max {
            return (full, false);
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let font_size = self.font_size(size);
        (name, max.to_bits(), &self.font.family, f32::from(font_size).to_bits(), size == Size::Map).hash(&mut h);
        let key = h.finish();
        let hit = ELIDED.with_borrow(|cache| match cache.get(&key) {
            Some((full_name, short)) if **full_name == *name => {
                Some(short.as_deref().map(|short| self.shape(short, size, color)))
            }
            _ => None,
        });
        let line = match hit {
            Some(line) => line,
            None => {
                let ts = self.window.text_system();
                let id = ts.resolve_font(&self.font_of(size));
                let short = crate::format::elide_middle(name, max, |c| {
                    ts.advance(id, font_size, c).map_or(0.0, |s| f32::from(s.width))
                });
                let line = short.as_deref().map(|short| self.shape(short, size, color));
                ELIDED.with_borrow_mut(|cache| {
                    if cache.len() >= ELIDED_MAX {
                        cache.clear();
                    }
                    cache.insert(key, (name.into(), short.map(String::into_boxed_str)));
                });
                line
            }
        };
        match line {
            Some(line) => (line, true),
            None => (full, false),
        }
    }

    /// `prefix` followed by "…", shaped (without an allocation once the scratch text is large enough).
    pub fn shape_with_ellipsis(&mut self, prefix: &str, size: Size, color: Rgba) -> ShapedLine {
        SCRATCH.with_borrow_mut(|text| {
            text.clear();
            text.push_str(prefix);
            text.push('…');
            self.shape(text, size, color)
        })
    }
}

/// `c` with its alpha multiplied by `a`.
pub fn faded(c: Rgba, a: f32) -> Rgba {
    Rgba { a: c.a * a, ..c }
}

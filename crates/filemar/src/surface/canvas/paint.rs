//! Painting a display list (API 0.9, `abi::canvas`): its items in order, each under the clips, transforms and
//! opacities that cover it, in theme colors; at most `CANVAS_PAINT_MAX` drawing elements (the rest is logged, once
//! per list). The hit areas of the items that have one are collected on the way.

use super::hit::{Area, HitArea, Shape};
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::controls::{error_color, good_color, warn_color};
use filemar_plugin_api::abi::{CANVAS_PAINT_MAX, ICON_LINK};
use filemar_plugin_api::canvas::{
    DisplayList, Element, Font, Line, Paint, Polygon, Rectangle, Text, TextAlign, ThemeColor,
};
use gpui::{
    App, BorderStyle, Bounds, ContentMask, Corners, Hsla, PathBuilder, Pixels, RenderImage, Rgba, SharedString,
    TextRun, Window, point, px, quad, size,
};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// An image and its faded copy.
pub(super) type Faded = (Arc<RenderImage>, Arc<RenderImage>);

/// Where the items of a group are drawn: (x, y) of an item is drawn at (x · s + dx, y · s + dy) in the canvas,
/// cut to `clip`, with `opacity`.
#[derive(Clone, Copy)]
struct Place {
    dx: f32,
    dy: f32,
    s: f32,
    clip: Option<Area>,
    opacity: f32,
}

impl Place {
    fn pt(&self, x: f32, y: f32) -> [f32; 2] {
        [x * self.s + self.dx, y * self.s + self.dy]
    }

    fn area(&self, r: &filemar_plugin_api::canvas::Rect) -> Area {
        let [x, y] = self.pt(r.x, r.y);
        Area { x, y, w: r.width * self.s, h: r.height * self.s }
    }
}

/// What a paint needs besides the window: the canvas's origin in the window, the theme, the images, the
/// transforms the plugin moved, the plugin's icons.
pub(super) struct Painting<'a> {
    pub origin: [f32; 2],
    pub palette: &'static Palette,
    pub images: &'a HashMap<String, Arc<RenderImage>>,
    pub moved: &'a HashMap<String, [f32; 3]>,
    pub plugin: &'a str,
    /// Faded copies of images painted with an opacity below 1, kept across paints: (the image's address, the
    /// step) → (the image, so the address stays its own, the copy).
    pub faded: &'a mut HashMap<(usize, u8), Faded>,
}

/// What a paint found: the hit areas (bottom to top) and how many drawing elements the list has.
pub(super) struct Painted {
    pub hits: Vec<HitArea>,
    pub elements: usize,
}

impl Painting<'_> {
    fn screen(&self, a: Area) -> Bounds<Pixels> {
        Bounds { origin: point(px(a.x + self.origin[0]), px(a.y + self.origin[1])), size: size(px(a.w), px(a.h)) }
    }

    fn color(&self, paint: Paint, opacity: f32) -> Option<Rgba> {
        let p = self.palette;
        let mut c = match paint {
            Paint::None => return None,
            Paint::Theme(theme) => match theme {
                ThemeColor::Text => p.text,
                ThemeColor::TextSecondary => p.text_secondary,
                ThemeColor::Accent => p.accent,
                ThemeColor::Selection => mix(p.content, p.accent, 0.18),
                ThemeColor::Background => p.content,
                ThemeColor::Divider => p.divider,
                ThemeColor::Error => error_color(p),
                ThemeColor::Warning => warn_color(p),
                ThemeColor::Success => good_color(p),
            },
            Paint::Color(color) => {
                let argb = if p.dark && color.dark >> 24 != 0 { color.dark } else { color.light };
                let channel = |shift: u32| ((argb >> shift) & 0xFF) as f32 / 255.0;
                Rgba { r: channel(16), g: channel(8), b: channel(0), a: channel(24) }
            }
        };
        c.a *= opacity;
        (c.a > 0.0).then_some(c)
    }

    /// Paints `list` (its background first); `window`'s content mask is the canvas's bounds.
    pub fn paint(&mut self, list: &DisplayList, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) -> Painted {
        let background = self.color(list.background, 1.0).unwrap_or(self.palette.content);
        window.paint_quad(quad(bounds, px(0.0), background, px(0.0), gpui::transparent_black(), BorderStyle::Solid));
        let mut place = Place { dx: 0.0, dy: 0.0, s: 1.0, clip: None, opacity: 1.0 };
        // The places to go back to: (index of the last item a group covers, the place before it).
        let mut groups: Vec<(usize, Place)> = Vec::new();
        let (mut hits, mut elements) = (Vec::new(), 0usize);
        for (at, item) in list.items.iter().enumerate() {
            while let Some(&(end, before)) = groups.last()
                && end < at
            {
                place = before;
                groups.pop();
            }
            let covers = |count: u32| at + count as usize;
            match &item.element {
                Element::Clip(c) => {
                    groups.push((covers(c.count), place));
                    let area = place.area(&c.rect);
                    place.clip = Some(place.clip.map_or(area, |outer| outer.intersect(&area)));
                    continue;
                }
                Element::Transform(t) => {
                    groups.push((covers(t.count), place));
                    let [dx, dy, s] = self.moved.get(&t.id).copied().unwrap_or([t.dx, t.dy, t.scale]);
                    let [x, y] = place.pt(dx, dy);
                    (place.dx, place.dy, place.s) = (x, y, s * place.s);
                    continue;
                }
                Element::Opacity(o) => {
                    groups.push((covers(o.count), place));
                    place.opacity *= o.opacity;
                    continue;
                }
                _ => {}
            }
            elements += 1;
            if elements > CANVAS_PAINT_MAX {
                continue;
            }
            let mask = place.clip.map(|c| ContentMask { bounds: self.screen(c) });
            let shape = window.with_content_mask(mask, |window| self.element(&item.element, &place, window, cx));
            if item.hit.is_some()
                && let Some(shape) = shape
            {
                hits.push(HitArea { item: at, shape, clip: place.clip });
            }
        }
        Painted { hits, elements }
    }

    /// Paints one drawing element; its shape in the canvas.
    fn element(&mut self, element: &Element, place: &Place, window: &mut Window, cx: &mut App) -> Option<Shape> {
        match element {
            Element::Rect(r) => Some(self.rect(r, place, window)),
            Element::Line(l) => self.line(l, place, window),
            Element::Polygon(p) => self.polygon(p, place, window),
            Element::Text(t) => self.text(t, place, window, cx),
            Element::Icon(i) => {
                let area = place.area(&i.rect);
                self.icon(&i.icon, area, place.opacity, window, cx);
                Some(Shape::Rect(area))
            }
            Element::Image(i) => {
                let area = place.area(&i.rect);
                if let Some(image) = self.images.get(&i.image).cloned() {
                    self.image(image, area, place.opacity, window);
                }
                Some(Shape::Rect(area))
            }
            Element::Clip(_) | Element::Transform(_) | Element::Opacity(_) => None,
        }
    }

    fn rect(&self, r: &Rectangle, place: &Place, window: &mut Window) -> Shape {
        let area = place.area(&r.rect);
        let fill = self.color(r.fill, place.opacity);
        let border = self.color(r.border, place.opacity).filter(|_| r.border_width > 0.0);
        if fill.is_some() || border.is_some() {
            let transparent = gpui::transparent_black();
            let fill: Hsla = fill.map_or(transparent, Hsla::from);
            let (width, color) = border.map_or((0.0, transparent), |c| (r.border_width * place.s, Hsla::from(c)));
            let q = quad(self.screen(area), px(r.radius * place.s), fill, px(width), color, BorderStyle::Solid);
            window.paint_quad(q);
        }
        Shape::Rect(area)
    }

    fn points(&self, points: &[filemar_plugin_api::canvas::Point], place: &Place) -> Vec<[f32; 2]> {
        points.iter().map(|p| place.pt(p.x, p.y)).collect()
    }

    fn path(&self, points: &[[f32; 2]], mut builder: PathBuilder, close: bool) -> Option<gpui::Path<Pixels>> {
        for (i, [x, y]) in points.iter().enumerate() {
            let at = point(px(x + self.origin[0]), px(y + self.origin[1]));
            if i == 0 { builder.move_to(at) } else { builder.line_to(at) }
        }
        if close {
            builder.close();
        }
        builder.build().ok()
    }

    fn line(&self, l: &Line, place: &Place, window: &mut Window) -> Option<Shape> {
        let points = self.points(&l.points, place);
        let width = l.width * place.s;
        if let Some(color) = self.color(l.color, place.opacity)
            && let Some(path) = self.path(&points, PathBuilder::stroke(px(width)), false)
        {
            window.paint_path(path, color);
        }
        Some(Shape::Line(points, width / 2.0))
    }

    fn polygon(&self, p: &Polygon, place: &Place, window: &mut Window) -> Option<Shape> {
        let points = self.points(&p.points, place);
        if let Some(color) = self.color(p.fill, place.opacity)
            && let Some(path) = self.path(&points, PathBuilder::fill(), true)
        {
            window.paint_path(path, color);
        }
        if p.border_width > 0.0
            && let Some(color) = self.color(p.border, place.opacity)
            && let Some(path) = self.path(&points, PathBuilder::stroke(px(p.border_width * place.s)), true)
        {
            window.paint_path(path, color);
        }
        Some(Shape::Polygon(points))
    }

    fn text(&self, t: &Text, place: &Place, window: &mut Window, cx: &mut App) -> Option<Shape> {
        let color = self.color(t.color, place.opacity)?;
        if t.text.is_empty() {
            return None;
        }
        let font = match t.font {
            Font::Ui => window.text_style().font(),
            Font::Mono => crate::theme::mono::mono_font(window),
        };
        let font_size = if t.font_size > 0.0 { t.font_size } else { m::FONT_BODY } * place.s;
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (t.text.as_str(), t.font == Font::Mono).hash(&mut h);
        let run = TextRun {
            len: t.text.len(),
            font,
            color: Hsla::from(color),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line =
            window.text_system().shape_line_by_hash(h.finish(), t.text.len(), px(font_size), &[run], None, || {
                SharedString::from(t.text.clone())
            });
        let width = f32::from(line.width());
        let [x, y] = place.pt(t.at.x, t.at.y);
        let x = match t.align {
            TextAlign::Left => x,
            TextAlign::Center => x - width / 2.0,
            TextAlign::Right => x - width,
        };
        let height = font_size * 1.25;
        let origin = point(px(x + self.origin[0]), px(y + self.origin[1]));
        let _ = line.paint(origin, px(height), gpui::TextAlign::Left, None, window, cx);
        Some(Shape::Rect(Area { x, y, w: width, h: height }))
    }

    fn icon(&mut self, id: &str, area: Area, opacity: f32, window: &mut Window, cx: &mut App) {
        if id == ICON_LINK {
            return self.link(area, opacity, window);
        }
        let icon = crate::shared::Shared::get(cx)
            .plugins
            .view
            .icon(self.plugin, id)
            .map(|set| set.at(area.w.max(area.h), window.scale_factor(), self.palette.dark).image);
        if let Some(image) = icon {
            self.image(image, area, opacity, window);
        }
    }

    /// filemar's link arrow filling `area`: a light square with an arrow bending up to the right.
    fn link(&self, a: Area, opacity: f32, window: &mut Window) {
        let fade = |mut c: Rgba| {
            c.a *= opacity;
            c
        };
        let square = quad(
            self.screen(a),
            px(2.0),
            fade(gpui::white().into()),
            px(1.0),
            fade(self.palette.divider),
            BorderStyle::Solid,
        );
        window.paint_quad(square);
        let at = |x: f32, y: f32| [a.x + a.w * x, a.y + a.h * y];
        let width = (a.w / 8.0).max(1.2);
        for points in [
            [at(0.28, 0.78), at(0.28, 0.45), at(0.45, 0.3), at(0.72, 0.3)].as_slice(),
            &[at(0.48, 0.14), at(0.72, 0.3), at(0.6, 0.54)],
        ] {
            if let Some(path) = self.path(points, PathBuilder::stroke(px(width)), false) {
                window.paint_path(path, fade(gpui::rgb(0x0F6CBD)));
            }
        }
    }

    fn image(&mut self, image: Arc<RenderImage>, area: Area, opacity: f32, window: &mut Window) {
        let image = if opacity < 1.0 { self.fade(image, opacity) } else { image };
        let b = self.screen(area);
        let _ = window.paint_image(b, b, Corners::default(), image, 0, false);
    }

    /// A copy of `image` with its alpha scaled by `opacity` (in 32 steps), kept for the next paints.
    fn fade(&mut self, image: Arc<RenderImage>, opacity: f32) -> Arc<RenderImage> {
        let step = (opacity.clamp(0.0, 1.0) * 32.0).round() as u8;
        let key = (Arc::as_ptr(&image) as usize, step);
        if let Some((_, faded)) = self.faded.get(&key) {
            return faded.clone();
        }
        let Some(bytes) = image.as_bytes(0) else { return image };
        let size = image.size(0);
        let mut bytes = bytes.to_vec();
        for p in bytes.as_chunks_mut::<4>().0 {
            p[3] = (u16::from(p[3]) * u16::from(step) / 32) as u8;
        }
        let (w, h) = (u32::try_from(size.width.0).unwrap_or(0), u32::try_from(size.height.0).unwrap_or(0));
        let Some(buffer) = image::RgbaImage::from_raw(w, h, bytes) else { return image };
        let faded = Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(buffer)]));
        self.faded.insert(key, (image, faded.clone()));
        faded
    }
}

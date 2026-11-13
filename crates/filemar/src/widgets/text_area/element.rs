//! Painting of a [`TextArea`]: only the lines in view are shaped (monospace, a tab drawn as one space so every byte
//! stays where it is), then the selection, the text, the IME's marking, the caret and a thin scroll bar thumb. The
//! geometry of the frame is kept ([`Layout`]) for the pointer, the keys and the input handler.

use super::TextArea;
use crate::theme::{Palette, metrics as m, mix, mono::mono_font};
use gpui::{
    App, Bounds, ContentMask, Element, ElementId, ElementInputHandler, Entity, Font, GlobalElementId, Hsla, LayoutId,
    PaintQuad, Pixels, ShapedLine, SharedString, Style, TextRun, UnderlineStyle, Window, fill, point, px, relative,
    size,
};

/// Room between the area's edge and the text.
pub(super) const PAD: f32 = 8.0;
/// Width of the caret.
const CARET: f32 = 1.5;
/// Width of the scroll bar's area at the right edge, the thumb in it, and its shortest length.
pub(super) const BAR: f32 = 12.0;
const THUMB: f32 = 5.0;
const THUMB_MIN: f32 = 24.0;

/// The geometry of the last frame.
pub(super) struct Layout {
    /// The whole area.
    pub bounds: Bounds<Pixels>,
    pub line_height: Pixels,
    pub font: Font,
    pub font_size: Pixels,
    pub color: Hsla,
    /// The first line shaped and the shaped lines in view from there on.
    pub first: usize,
    pub shaped: Vec<ShapedLine>,
    /// The thumb's top and length within the bar (`None`: everything fits) and the largest vertical scroll.
    pub thumb: Option<(Pixels, Pixels)>,
    pub max_scroll_y: Pixels,
}

impl Layout {
    /// The window position of line `line`'s top left (scrolled).
    pub fn line_origin(&self, line: usize, scroll: gpui::Point<Pixels>) -> gpui::Point<Pixels> {
        let b = self.bounds;
        point(b.left() + px(PAD) - scroll.x, b.top() + px(PAD) + self.line_height * line as f32 - scroll.y)
    }

    /// The text area's height for lines.
    pub fn viewport(&self) -> Pixels {
        (self.bounds.size.height - px(2.0 * PAD)).max(self.line_height)
    }
}

impl TextArea {
    /// Line `line` as drawn: shaped in the editor's font and `color`, tabs as spaces.
    pub(super) fn shape(
        &self,
        line: usize,
        font: &Font,
        font_size: Pixels,
        color: Hsla,
        window: &Window,
    ) -> ShapedLine {
        let range = self.line_range(line);
        let text = &self.text[range.clone()];
        let shown: SharedString =
            if text.contains('\t') { text.replace('\t', " ").into() } else { text.to_owned().into() };
        let run = TextRun {
            len: shown.len(),
            font: font.clone(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = match self.marked.as_ref().map(|m| m.start.max(range.start)..m.end.min(range.end)) {
            Some(m) if m.start < m.end => {
                let (a, b) = (m.start - range.start, m.end - range.start);
                let underline = Some(UnderlineStyle { color: None, thickness: px(1.0), wavy: false });
                vec![
                    TextRun { len: a, ..run.clone() },
                    TextRun { len: b - a, underline, ..run.clone() },
                    TextRun { len: shown.len() - b, ..run },
                ]
                .into_iter()
                .filter(|r| r.len > 0)
                .collect()
            }
            _ => vec![run],
        };
        window.text_system().shape_line(shown, font_size, &runs, None)
    }

    /// The x of byte `offset` in its line (from the line's start), shaping the line when it is not in view.
    pub(super) fn x_of(&self, offset: usize, window: &Window) -> Pixels {
        let Some(layout) = &self.layout else { return Pixels::ZERO };
        let line = self.lines.line_of(offset);
        let local = offset - self.line_range(line).start;
        match layout.shaped.get(line.wrapping_sub(layout.first)) {
            Some(shaped) => shaped.x_for_index(local),
            None => self.shape(line, &layout.font, layout.font_size, layout.color, window).x_for_index(local),
        }
    }

    /// The byte offset nearest to x `x` (from the line's start) in line `line`.
    pub(super) fn offset_in_line(&self, line: usize, x: Pixels, window: &Window) -> usize {
        let Some(layout) = &self.layout else { return 0 };
        let start = self.line_range(line).start;
        let index = match layout.shaped.get(line.wrapping_sub(layout.first)) {
            Some(shaped) => shaped.closest_index_for_x(x),
            None => self.shape(line, &layout.font, layout.font_size, layout.color, window).closest_index_for_x(x),
        };
        self.fix(start + index)
    }
}

pub struct AreaElement {
    pub area: Entity<TextArea>,
    pub palette: &'static Palette,
}

pub struct Prepainted {
    lines: Vec<(gpui::Point<Pixels>, ShapedLine)>,
    selection: Vec<PaintQuad>,
    caret: Option<PaintQuad>,
    thumb: Option<PaintQuad>,
    line_height: Pixels,
}

impl gpui::IntoElement for AreaElement {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for AreaElement {
    type RequestLayoutState = ();
    type PrepaintState = Prepainted;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Prepainted {
        let (font, font_size) = (mono_font(window), px(m::FONT_MONO));
        let line_height = px((m::FONT_MONO * 1.45).round());
        let p = self.palette;
        self.area.update(cx, |area, _| {
            // The previous frame's geometry, for revealing the caret before this frame's lines are shaped.
            let mut layout = area.layout.take().unwrap_or_else(|| Layout {
                bounds,
                line_height,
                font: font.clone(),
                font_size,
                color: p.text.into(),
                first: 0,
                shaped: Vec::new(),
                thumb: None,
                max_scroll_y: Pixels::ZERO,
            });
            (layout.bounds, layout.line_height, layout.font, layout.font_size) = (bounds, line_height, font, font_size);
            layout.color = p.text.into();
            let viewport = layout.viewport();
            let total = line_height * area.lines.len() as f32;
            layout.max_scroll_y = (total - viewport).max(Pixels::ZERO);
            let advance = window
                .text_system()
                .advance(window.text_system().resolve_font(&layout.font), font_size, 'M')
                .map_or(px(m::FONT_MONO * 0.6), |s| s.width);
            let width = bounds.size.width - px(2.0 * PAD + BAR);
            let max_x = (advance * area.lines.widest as f32 + px(CARET) - width).max(Pixels::ZERO);
            // The widest line is counted in bytes: a caret further right than that may scroll further.
            let mut max_x = max_x;
            if std::mem::take(&mut area.reveal) {
                let c = area.cursor();
                let line = area.lines.line_of(c);
                let y = line_height * line as f32;
                area.scroll.y = area.scroll.y.min(y).max(y + line_height - viewport);
                let range = area.line_range(line);
                let x = area.shape(line, &layout.font, font_size, layout.color, window).x_for_index(c - range.start);
                area.scroll.x = area.scroll.x.min(x).max(x + px(CARET) - width).max(Pixels::ZERO);
                max_x = max_x.max(area.scroll.x);
            }
            area.scroll.y = area.scroll.y.clamp(Pixels::ZERO, layout.max_scroll_y);
            area.scroll.x = area.scroll.x.clamp(Pixels::ZERO, max_x);
            let first = (area.scroll.y / line_height).floor() as usize;
            let count = (viewport / line_height).ceil() as usize + 1;
            let last = (first + count).min(area.lines.len());
            layout.first = first;
            layout.shaped =
                (first..last).map(|i| area.shape(i, &layout.font, font_size, layout.color, window)).collect();
            layout.thumb = (layout.max_scroll_y > Pixels::ZERO).then(|| {
                let bar = bounds.size.height;
                let thumb = (bar * (viewport / total)).max(px(THUMB_MIN)).min(bar);
                ((bar - thumb) * (area.scroll.y / layout.max_scroll_y), thumb)
            });
            let mut selection = Vec::new();
            let mut lines = Vec::with_capacity(layout.shaped.len());
            let mut tint = p.accent;
            tint.a = 0.35;
            for (i, shaped) in layout.shaped.iter().enumerate() {
                let line = first + i;
                let origin = layout.line_origin(line, area.scroll);
                let range = area.line_range(line);
                let (a, b) = (area.selected.start.max(range.start), area.selected.end.min(range.end + 1));
                if a < b || (a == b && area.selected.start < range.start && area.selected.end > range.end) {
                    let x0 = shaped.x_for_index(a.min(range.end) - range.start);
                    // A selected line break shows as a little room after the line.
                    let x1 = shaped.x_for_index(b.min(range.end) - range.start)
                        + if b > range.end { advance * 0.5 } else { Pixels::ZERO };
                    let rect = Bounds::from_corners(
                        point(origin.x + x0, origin.y),
                        point(origin.x + x1, origin.y + line_height),
                    );
                    selection.push(fill(rect, tint));
                }
                lines.push((origin, shaped.clone()));
            }
            let c = area.cursor();
            let caret_line = area.lines.line_of(c);
            let caret =
                layout.shaped.get(caret_line.wrapping_sub(first)).filter(|_| area.focus.is_focused(window)).map(
                    |shaped| {
                        let origin = layout.line_origin(caret_line, area.scroll);
                        let x = shaped.x_for_index(c - area.line_range(caret_line).start);
                        fill(Bounds::new(point(origin.x + x, origin.y), size(px(CARET), line_height)), p.text)
                    },
                );
            let thumb = layout.thumb.map(|(top, len)| {
                let x = bounds.right() - px((BAR + THUMB) / 2.0);
                let rect = Bounds::new(point(x, bounds.top() + top), size(px(THUMB), len));
                fill(rect, mix(p.content, p.text, 0.35)).corner_radii(px(THUMB / 2.0))
            });
            area.layout = Some(layout);
            Prepainted { lines, selection, caret, thumb, line_height }
        })
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        pre: &mut Prepainted,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.area.read(cx).focus.clone();
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.area.clone()), cx);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for quad in pre.selection.drain(..) {
                window.paint_quad(quad);
            }
            for (origin, line) in pre.lines.drain(..) {
                let _ = line.paint(origin, pre.line_height, gpui::TextAlign::Left, None, window, cx);
            }
            if let Some(caret) = pre.caret.take() {
                window.paint_quad(caret);
            }
            if let Some(thumb) = pre.thumb.take() {
                window.paint_quad(thumb);
            }
        });
    }
}

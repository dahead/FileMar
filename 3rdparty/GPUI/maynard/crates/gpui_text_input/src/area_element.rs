//! The lines of a multi-line [`TextInput`] ([`TextInput::multiline`]), for lists with one entry per
//! line: every line shaped, the selection across lines, the caret, and the field scrolled so the caret stays in
//! view – sideways together, vertically with the host's overlay scroll bar.

use super::area::{Revealed, shape};
use super::host::{FieldColors, host};
use super::input::TextInput;
use super::lines::row_of;
use super::painted::{CARET, scroll_for, scrolled_into_view};
use gpui::{
    App, Bounds, ContentMask, Element, ElementId, ElementInputHandler, Entity, GlobalElementId,
    Hsla, LayoutId, PaintQuad, Pixels, Point, ShapedLine, Style, TextRun, UnderlineStyle, Window,
    fill, point, px, relative, size,
};
use std::ops::Range;

/// The runs of the line `range` of the text: underlined where it overlaps the IME's `marked` text.
fn runs_for(range: &Range<usize>, marked: Option<&Range<usize>>, run: TextRun) -> Vec<TextRun> {
    let Some(m) = marked.filter(|m| m.start < range.end && m.end > range.start) else {
        return vec![TextRun {
            len: range.len(),
            ..run
        }];
    };
    let (a, b) = (m.start.max(range.start), m.end.min(range.end));
    let underline = Some(UnderlineStyle {
        color: Some(run.color),
        thickness: px(1.0),
        wavy: false,
    });
    [
        TextRun {
            len: a - range.start,
            ..run.clone()
        },
        TextRun {
            len: b - a,
            underline,
            ..run.clone()
        },
        TextRun {
            len: range.end - b,
            ..run
        },
    ]
    .into_iter()
    .filter(|r| r.len > 0)
    .collect()
}

/// The lines of a multi-line field; the owner puts it in a scroll container tracked by the field's handle.
pub struct AreaElement {
    pub input: Entity<TextInput>,
    pub colors: FieldColors,
}

pub struct AreaPrepaint {
    /// Where the first line starts: the element's corner, moved sideways by the scroll offset.
    origin: Point<Pixels>,
    lines: Vec<ShapedLine>,
    selection: Vec<PaintQuad>,
    cursor: Option<PaintQuad>,
}

impl gpui::IntoElement for AreaElement {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for AreaElement {
    type RequestLayoutState = ();
    type PrepaintState = AreaPrepaint;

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
        let input = self.input.read(cx).parts();
        let content = input.buffer.text();
        let text = if content.is_empty() {
            input.placeholder.as_ref()
        } else {
            content
        };
        let lines = text.bytes().filter(|&b| b == b'\n').count() + 1;
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = (window.line_height() * lines as f32).into();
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
    ) -> AreaPrepaint {
        let input = self.input.read(cx).parts();
        // This element paints fields of several lines only.
        let Some(area) = input.shape.area() else {
            return AreaPrepaint {
                origin: bounds.origin,
                lines: Vec::new(),
                selection: Vec::new(),
                cursor: None,
            };
        };
        let content = input.buffer.text();
        let colors = self.colors;
        let style = window.text_style();
        let lh = window.line_height();
        let empty = content.is_empty();
        let (text, color): (&str, Hsla) = if empty {
            (input.placeholder.as_ref(), colors.placeholder)
        } else {
            (content, style.color)
        };
        let run = TextRun {
            len: 0,
            font: style.font(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let marked = input.buffer.marked().filter(|_| !empty);
        let mut lines = Vec::new();
        let mut ranges = Vec::new();
        let mut widest = px(0.);
        let mut start = 0;
        for part in text.split('\n') {
            let range = start..start + part.len();
            let line = shape(part, &runs_for(&range, marked, run.clone()), window);
            widest = widest.max(line.width);
            start = range.end + 1;
            lines.push(line);
            ranges.push(range);
        }
        let c = if empty { 0 } else { input.buffer.caret() };
        let row = if empty { 0 } else { row_of(content, c) };
        let caret_x = lines[row].x_for_index(c - ranges[row].start);
        let focused = input.focus.is_focused(window);
        let scroll = if empty || !focused {
            px(0.)
        } else {
            px(scroll_for(
                f32::from(input.painted.scroll_x()),
                f32::from(caret_x),
                f32::from(widest),
                f32::from(bounds.size.width),
            ))
        };
        let left = bounds.left() - scroll;
        let top = |i: usize| bounds.top() + lh * i as f32;
        let sel = &input.buffer.selected();
        let mut selection = Vec::new();
        if !empty && !sel.is_empty() {
            // A selected line break shows as a narrow block after the line's end.
            let line_break = lh * 0.3;
            for (i, (range, line)) in ranges.iter().zip(&lines).enumerate() {
                if sel.start > range.end || sel.end <= range.start {
                    continue;
                }
                let a = line.x_for_index(sel.start.max(range.start) - range.start);
                let b = line.x_for_index(sel.end.min(range.end) - range.start)
                    + if sel.end > range.end {
                        line_break
                    } else {
                        px(0.)
                    };
                let rect =
                    Bounds::from_corners(point(left + a, top(i)), point(left + b, top(i + 1)));
                selection.push(fill(rect, colors.selection));
            }
        }
        let cursor = (empty || sel.is_empty()).then(|| {
            fill(
                Bounds::new(point(left + caret_x, top(row)), size(px(CARET), lh)),
                colors.caret,
            )
        });
        let view = area.scroll().bounds();
        let wanted = Revealed {
            caret: c,
            len: content.len(),
        };
        let reveal = focused && area.revealed() != Some(wanted) && view.size.height > px(0.);
        let mut scrolled = false;
        if reveal {
            let offset = area.scroll().offset();
            let y = scrolled_into_view(
                f32::from(offset.y),
                f32::from(top(row) - view.top()),
                f32::from(lh),
                f32::from(view.size.height),
                f32::from(area.scroll().max_offset().y),
            );
            if y != f32::from(offset.y) {
                area.scroll().set_offset(point(offset.x, px(y)));
                scrolled = true;
            }
        }
        if input.painted.scroll_x() != scroll || input.painted.was_focused() != focused || reveal {
            // The whole field, not its long content, is what a scroll area around it moves into view.
            let target = if view.size.height > px(0.) {
                view
            } else {
                bounds
            };
            let revealed = self.input.update(cx, |input, _| {
                let (_, painted, shape) = input.parts_mut();
                if reveal && let Some(area) = shape.area_mut() {
                    area.set_revealed(wanted);
                }
                painted.update(scroll, focused, window)
            });
            if revealed && let Some(host) = host(cx) {
                host.reveal(target, window);
            }
        }
        if scrolled {
            window.request_animation_frame();
        }
        AreaPrepaint {
            origin: point(left, bounds.top()),
            lines,
            selection,
            cursor,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        pre: &mut AreaPrepaint,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.input.read(cx).parts().focus.clone();
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        let lh = window.line_height();
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for quad in pre.selection.drain(..) {
                window.paint_quad(quad);
            }
            for (i, line) in pre.lines.iter().enumerate() {
                let at = point(pre.origin.x, pre.origin.y + lh * i as f32);
                let _ = line.paint(at, lh, gpui::TextAlign::Left, None, window, cx);
            }
            if focus.is_focused(window)
                && let Some(cursor) = pre.cursor.take()
            {
                window.paint_quad(cursor);
            }
        });
        self.input
            .update(cx, |input, _| input.parts_mut().1.set_bounds(bounds));
    }
}

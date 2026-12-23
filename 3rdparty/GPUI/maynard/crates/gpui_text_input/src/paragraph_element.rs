//! Painting of a [`TextInput`] of one paragraph ([`TextInput::paragraph`]): the text wrapped at the field's width, the
//! selection over its rows and the caret. The element is as tall as its rows.

use super::host::FieldColors;
use super::input::TextInput;
use super::painted::CARET;
use gpui::{
    App, AvailableSpace, Bounds, ContentMask, Element, ElementId, ElementInputHandler, Entity,
    GlobalElementId, LayoutId, PaintQuad, Pixels, SharedString, Style, TextRun, UnderlineStyle,
    Window, WrappedLine, fill, point, px, relative, size,
};
use gpui_focus::reveal_on_arrival;
use std::ops::Range;

pub(crate) struct ParagraphElement {
    pub input: Entity<TextInput>,
    pub colors: FieldColors,
}

pub(crate) struct ParagraphPrepaint {
    line: Option<WrappedLine>,
    selection: Vec<PaintQuad>,
    cursor: Option<PaintQuad>,
}

/// The text of a field with its runs, to be wrapped at any width.
#[derive(Clone)]
struct Wrapping {
    text: SharedString,
    runs: Vec<TextRun>,
    font_size: Pixels,
}

impl Wrapping {
    /// The text of `input`, or its placeholder.
    fn of(input: &TextInput, colors: FieldColors, window: &Window) -> Wrapping {
        let parts = input.parts();
        let content = parts.buffer.text();
        let style = window.text_style();
        let (text, color) = if content.is_empty() {
            (
                parts.placeholder.clone(),
                parts
                    .options
                    .placeholder_color(style.color, colors.placeholder),
            )
        } else {
            // A paragraph has no line breaks; one that came with the text takes the room of a space.
            (content.replace('\n', " ").into(), style.color)
        };
        let run = TextRun {
            len: text.len(),
            font: style.font(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let marked = parts.buffer.marked().filter(|_| !content.is_empty());
        let runs = marked.map_or_else(|| vec![run.clone()], |marked| marked_runs(marked, &run));
        Wrapping {
            text,
            runs,
            font_size: style.font_size.to_pixels(window.rem_size()),
        }
    }

    fn at(self, width: Option<Pixels>, window: &Window) -> Option<WrappedLine> {
        // A text that cannot be shaped is not shown.
        let lines = window
            .text_system()
            .shape_text(self.text, self.font_size, &self.runs, width, None)
            .ok()?;
        lines.into_iter().next()
    }
}

/// The runs of a text with the input method's `marked` part underlined.
fn marked_runs(marked: &Range<usize>, run: &TextRun) -> Vec<TextRun> {
    let part = |len: usize, underline: Option<UnderlineStyle>| TextRun {
        len,
        underline,
        ..run.clone()
    };
    let underline = UnderlineStyle {
        color: Some(run.color),
        thickness: px(1.0),
        wavy: false,
    };
    let runs = [
        part(marked.start, None),
        part(marked.end - marked.start, Some(underline)),
        part(run.len - marked.end, None),
    ];
    runs.into_iter().filter(|run| run.len > 0).collect()
}

/// The parts of the rows of `line` that `selected` covers, from the paragraph's upper left corner.
fn selected_areas(line: &WrappedLine, selected: &Range<usize>, row: Pixels) -> Vec<Bounds<Pixels>> {
    let place = |index: usize| line.position_for_index(index, row).unwrap_or_default();
    let (start, end) = (place(selected.start), place(selected.end));
    let rows = (f32::from(end.y - start.y) / f32::from(row)).round() as usize;
    (0..=rows)
        .map(|index| {
            let top = start.y + row * index as f32;
            let left = if index == 0 { start.x } else { px(0.) };
            let right = if index == rows { end.x } else { line.width() };
            Bounds::from_corners(point(left, top), point(right.max(left), top + row))
        })
        .collect()
}

impl Element for ParagraphElement {
    type RequestLayoutState = ();
    type PrepaintState = ParagraphPrepaint;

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
        let wrapping = Wrapping::of(self.input.read(cx), self.colors, window);
        let row = window.line_height();
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let measure = move |known: gpui::Size<Option<Pixels>>,
                            available: gpui::Size<AvailableSpace>,
                            window: &mut Window,
                            _: &mut App| {
            let width = known.width.or(match available.width {
                AvailableSpace::Definite(width) => Some(width),
                AvailableSpace::MinContent | AvailableSpace::MaxContent => None,
            });
            let line = wrapping.clone().at(width, window);
            let wrapped = line.map_or(size(px(0.), row), |line| line.size(row));
            size(width.unwrap_or(wrapped.width), wrapped.height.max(row))
        };
        (window.request_measured_layout(style, measure), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> ParagraphPrepaint {
        let input = self.input.read(cx);
        let line = Wrapping::of(input, self.colors, window).at(Some(bounds.size.width), window);
        let row = window.line_height();
        let parts = input.parts();
        let empty = parts.buffer.text().is_empty();
        let selected = parts.buffer.selected();
        let mut selection = Vec::new();
        let mut cursor = None;
        if empty || selected.is_empty() {
            let caret = if empty { 0 } else { parts.buffer.caret() };
            let place = line
                .as_ref()
                .and_then(|line| line.position_for_index(caret, row))
                .unwrap_or_default();
            // A space at the end of a full row may stand beside the field.
            let x = place.x.min(bounds.size.width - px(CARET)).max(px(0.));
            let caret = Bounds::new(bounds.origin + point(x, place.y), size(px(CARET), row));
            cursor = Some(fill(caret, self.colors.caret));
        } else if let Some(line) = &line {
            let areas = selected_areas(line, &selected, row).into_iter();
            selection.extend(areas.map(|area| {
                fill(
                    Bounds::new(bounds.origin + area.origin, area.size),
                    self.colors.selection,
                )
            }));
        }
        let focus = parts.focus.clone();
        reveal_on_arrival(&focus, bounds, window, cx);
        ParagraphPrepaint {
            line,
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
        pre: &mut ParagraphPrepaint,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.input.read(cx).parts().focus.clone();
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        let row = window.line_height();
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for quad in pre.selection.drain(..) {
                window.paint_quad(quad);
            }
            if let Some(line) = &pre.line {
                let _ = line.paint(bounds.origin, row, gpui::TextAlign::Left, None, window, cx);
            }
            if focus.is_focused(window)
                && let Some(cursor) = pre.cursor.take()
            {
                window.paint_quad(cursor);
            }
        });
        let line = pre.line.take();
        self.input.update(cx, |input, _| {
            let (_, painted, shape) = input.parts_mut();
            painted.set_bounds(bounds);
            if let Some((paragraph, line)) = shape.paragraph_mut().zip(line) {
                paragraph.record(line, row);
            }
        });
    }
}

//! Painting of [`TextInput`]: the shaped line, selection, caret and IME marking, plus the platform input handler
//! ([`EntityInputHandler`]) through which typed text arrives. Colors come from the theme palette.

use super::text_area::AreaElement;
use super::text_history::Edit;
use super::text_input::{TextInput, utf16_range_in};
use crate::theme::Palette;
use gpui::{
    App, Bounds, ContentMask, Context, CursorStyle, Element, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, GlobalElementId, InteractiveElement as _, IntoElement, LayoutId, MouseButton, PaintQuad,
    ParentElement as _, Pixels, Render, ShapedLine, StatefulInteractiveElement as _, Style, Styled as _, TextRun,
    UTF16Selection, UnderlineStyle, Window, div, fill, point, px, relative, size,
};
use std::ops::Range;

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range);
        actual.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_owned())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: self.range_to_utf16(&self.selected), reversed: self.reversed })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|r| self.range_to_utf16(r))
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.marked = None;
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range =
            range.as_ref().map(|r| self.range_from_utf16(r)).or(self.marked.clone()).unwrap_or(self.selected.clone());
        // A composition was a step since it began.
        if self.marked.is_some() {
            self.replace(range, text, cx);
        } else {
            self.edit(Edit::Typing, range, text, cx);
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        new_selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range =
            range.as_ref().map(|r| self.range_from_utf16(r)).or(self.marked.clone()).unwrap_or(self.selected.clone());
        if self.marked.is_none() && !text.is_empty() {
            self.history.before(Edit::Typing, self.snapshot(), text);
        }
        self.content.replace_range(range.clone(), text);
        self.marked = (!text.is_empty()).then(|| range.start..range.start + text.len());
        // The IME's caret counts in the composition (`text`), not in the whole field.
        self.selected = new_selected
            .as_ref()
            .map(|r| utf16_range_in(text, r))
            .map(|r| r.start + range.start..r.end + range.start)
            .unwrap_or_else(|| range.start + text.len()..range.start + text.len());
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        if self.area.is_some() {
            return self.area_bounds_for(self.range_from_utf16(&range), window);
        }
        let layout = self.last_layout.as_ref()?;
        let range = self.range_from_utf16(&range);
        let left = bounds.left() - self.scroll_x;
        Some(Bounds::from_corners(
            point(left + layout.x_for_index(range.start), bounds.top()),
            point(left + layout.x_for_index(range.end), bounds.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        p: gpui::Point<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        if self.area.is_some() {
            self.last_bounds?.localize(&p)?;
            return Some(self.offset_to_utf16(self.area_index_at(p, window)));
        }
        let local = self.last_bounds?.localize(&p)?;
        let index = self.last_layout.as_ref()?.index_for_x(local.x + self.scroll_x)?;
        Some(self.offset_to_utf16(self.char_floor(index)))
    }
}

/// The field's line; drawn inside whatever frame the owner puts around it.
pub struct TextElement {
    input: Entity<TextInput>,
    palette: &'static Palette,
}

/// Width of the caret.
pub(super) const CARET: f32 = 1.5;

/// How far a line of `line` width is moved to the left in a field of `field` width, so the caret at `caret` (from
/// the line's start) is inside the field: the smallest move away from `scroll`, the move before. A line that fits
/// is not moved, and no room is left empty after the line's end (but for the caret).
pub(super) fn scroll_for(scroll: f32, caret: f32, line: f32, field: f32) -> f32 {
    let scroll = scroll.min(caret).max(caret + CARET - field);
    scroll.min(line + CARET - field).max(0.0)
}

pub struct Prepainted {
    /// Where the line starts: the field's left edge, moved by the scroll offset.
    origin: gpui::Point<Pixels>,
    line: Option<ShapedLine>,
    cursor: Option<PaintQuad>,
    selection: Option<PaintQuad>,
}

impl IntoElement for TextElement {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for TextElement {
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
        style.size.height = window.line_height().into();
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
        let input = self.input.read(cx);
        let style = window.text_style();
        let p = self.palette;
        let (text, color) = if input.content.is_empty() {
            (input.placeholder.clone(), p.text_tertiary.into())
        } else if input.masked {
            // One star per byte keeps every cursor position of the text a position of the stars.
            ("*".repeat(input.content.len()).into(), style.color)
        } else {
            (input.content.clone().into(), style.color)
        };
        let run = TextRun {
            len: text.len(),
            font: style.font(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = match input.marked.as_ref().filter(|_| !input.content.is_empty()) {
            Some(m) => [
                TextRun { len: m.start, ..run.clone() },
                TextRun {
                    len: m.end - m.start,
                    underline: Some(UnderlineStyle { color: Some(run.color), thickness: px(1.0), wavy: false }),
                    ..run.clone()
                },
                TextRun { len: text.len() - m.end, ..run },
            ]
            .into_iter()
            .filter(|r| r.len > 0)
            .collect(),
            None => vec![run],
        };
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line = window.text_system().shape_line(text, font_size, &runs, None);
        let empty = input.content.is_empty();
        let caret_x = if empty { px(0.) } else { line.x_for_index(input.cursor()) };
        // A long text is moved so the caret stays in view; a field without the focus shows its start.
        let scroll = if empty || !input.focus.is_focused(window) {
            px(0.)
        } else {
            let field = f32::from(bounds.size.width);
            px(scroll_for(f32::from(input.scroll_x), f32::from(caret_x), f32::from(line.width), field))
        };
        let left = bounds.left() - scroll;
        let (selection, cursor) = if empty || input.selected.is_empty() {
            let caret = Bounds::new(point(left + caret_x, bounds.top()), size(px(CARET), bounds.size.height));
            (None, Some(fill(caret, p.text)))
        } else {
            let a = line.x_for_index(input.selected.start);
            let b = line.x_for_index(input.selected.end);
            let mut tint = p.accent;
            tint.a = 0.35;
            let rect = Bounds::from_corners(point(left + a, bounds.top()), point(left + b, bounds.bottom()));
            (Some(fill(rect, tint)), None)
        };
        let focused = input.focus.is_focused(window);
        if input.scroll_x != scroll || input.was_focused != focused {
            self.input.update(cx, |input, _| {
                input.scroll_x = scroll;
                super::focus::reveal_on_focus(focused, &mut input.was_focused, bounds, window);
            });
        }
        Prepainted { origin: point(left, bounds.top()), line: Some(line), cursor, selection }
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
        let focus = self.input.read(cx).focus.clone();
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.input.clone()), cx);
        let Some(line) = pre.line.take() else { return };
        // The moved line is cut off at the field's edges.
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            if let Some(selection) = pre.selection.take() {
                window.paint_quad(selection);
            }
            let _ = line.paint(pre.origin, window.line_height(), gpui::TextAlign::Left, None, window, cx);
            if focus.is_focused(window)
                && let Some(cursor) = pre.cursor.take()
            {
                window.paint_quad(cursor);
            }
        });
        self.input.update(cx, |input, _| {
            input.last_layout = Some(line);
            input.last_bounds = Some(bounds);
        });
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.try_global::<crate::shared::Shared>().map(|s| s.settings.theme).unwrap_or_default();
        let palette = crate::theme::palette(theme, window);
        let field = match &self.area {
            // Several lines: a scroll container with the overlay bar, as tall as the frame around it.
            Some(area) => div().h_full().child(
                div()
                    .relative()
                    .size_full()
                    .child(
                        div()
                            .id(ElementId::View(cx.entity_id()))
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&area.scroll)
                            .child(AreaElement { input: cx.entity(), palette }),
                    )
                    .children(super::scroll::scrollbar(&area.scroll, palette)),
            ),
            None => div().items_center().child(TextElement { input: cx.entity(), palette }),
        };
        field
            .flex()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .key_context("TextInput")
            .track_focus(&self.focus)
            .cursor(CursorStyle::IBeam)
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_move(cx.listener(Self::mouse_move))
    }
}

#[cfg(test)]
mod tests {
    use super::{CARET, scroll_for};

    #[test]
    fn the_line_scrolls_to_keep_the_caret_in_view() {
        // A line that fits never moves.
        assert_eq!(scroll_for(0.0, 80.0, 80.0, 100.0), 0.0);
        assert_eq!(scroll_for(30.0, 10.0, 80.0, 100.0), 0.0);
        // The caret at the end of a long line: the end is at the field's right edge.
        assert_eq!(scroll_for(0.0, 300.0, 300.0, 100.0), 200.0 + CARET);
        // Moving left inside the visible part does not scroll; past the left edge it does.
        assert_eq!(scroll_for(200.0, 250.0, 300.0, 100.0), 200.0);
        assert_eq!(scroll_for(200.0, 150.0, 300.0, 100.0), 150.0);
        assert_eq!(scroll_for(200.0, 0.0, 300.0, 100.0), 0.0);
        // Text deleted at the end: no empty room stays after the line.
        assert_eq!(scroll_for(200.0, 120.0, 120.0, 100.0), 20.0 + CARET);
    }
}

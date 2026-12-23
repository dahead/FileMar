//! Painting of a one-line [`TextInput`] (the shaped line, selection, caret and input method marking) and the
//! field's element tree. Colors, the scroll bar's of several lines too, come from the host; the open context menu
//! lies at the click.

use super::area_element::AreaElement;
use super::host::{FieldColors, host};
use super::input::TextInput;
use super::painted::{CARET, scroll_for};
use super::paragraph_element::ParagraphElement;
use super::shape::Shape;
use gpui::{
    App, Axis, Bounds, ContentMask, Context, CursorStyle, Element, ElementId, ElementInputHandler,
    Entity, GlobalElementId, InteractiveElement as _, IntoElement, LayoutId, MouseButton,
    PaintQuad, ParentElement as _, Pixels, Render, ShapedLine, StatefulInteractiveElement as _,
    Style, Styled as _, TextRun, UnderlineStyle, Window, div, fill, point, px, relative, size,
};
use gpui_focus::reveal_on_arrival;
use gpui_popup::Placement;
use gpui_popup_menu::PopupMenu;
use gpui_scroll_area::Scrollbar;

/// The field's line; drawn inside whatever frame the owner puts around it.
pub(crate) struct TextElement {
    input: Entity<TextInput>,
    colors: FieldColors,
}

pub(crate) struct Prepainted {
    /// Where the line starts: the field's left edge, moved by the scroll offset.
    origin: gpui::Point<Pixels>,
    line: Option<ShapedLine>,
    cursor: Option<PaintQuad>,
    selection: Option<PaintQuad>,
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
        let input = self.input.read(cx).parts();
        let content = input.buffer.text();
        let style = window.text_style();
        let colors = self.colors;
        let (text, color) = if content.is_empty() {
            (
                input.placeholder.clone(),
                input
                    .options
                    .placeholder_color(style.color, colors.placeholder),
            )
        } else if input.options.masked {
            // One star per byte keeps every cursor position of the text a position of the stars.
            ("*".repeat(content.len()).into(), style.color)
        } else {
            (content.to_owned().into(), style.color)
        };
        let run = TextRun {
            len: text.len(),
            font: style.font(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = match input.buffer.marked().filter(|_| !content.is_empty()) {
            Some(m) => [
                TextRun {
                    len: m.start,
                    ..run.clone()
                },
                TextRun {
                    len: m.end - m.start,
                    underline: Some(UnderlineStyle {
                        color: Some(run.color),
                        thickness: px(1.0),
                        wavy: false,
                    }),
                    ..run.clone()
                },
                TextRun {
                    len: text.len() - m.end,
                    ..run
                },
            ]
            .into_iter()
            .filter(|r| r.len > 0)
            .collect(),
            None => vec![run],
        };
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line = window
            .text_system()
            .shape_line(text, font_size, &runs, None);
        let empty = content.is_empty();
        let caret_x = if empty {
            px(0.)
        } else {
            line.x_for_index(input.buffer.caret())
        };
        // A long text is moved so the caret stays in view; a field without the focus shows its start.
        let scroll = if empty || !input.focus.is_focused(window) {
            px(0.)
        } else {
            let field = f32::from(bounds.size.width);
            px(scroll_for(
                f32::from(input.painted.scroll_x()),
                f32::from(caret_x),
                f32::from(line.width),
                field,
            ))
        };
        let left = bounds.left() - scroll;
        let selected = input.buffer.selected();
        let (selection, cursor) = if empty || selected.is_empty() {
            let caret = Bounds::new(
                point(left + caret_x, bounds.top()),
                size(px(CARET), bounds.size.height),
            );
            (None, Some(fill(caret, colors.caret)))
        } else {
            let a = line.x_for_index(selected.start);
            let b = line.x_for_index(selected.end);
            let rect = Bounds::from_corners(
                point(left + a, bounds.top()),
                point(left + b, bounds.bottom()),
            );
            (Some(fill(rect, colors.selection)), None)
        };
        let focus = input.focus.clone();
        if input.painted.scroll_x() != scroll {
            self.input
                .update(cx, |input, _| input.parts_mut().1.set_scroll_x(scroll));
        }
        reveal_on_arrival(&focus, bounds, window, cx);
        Prepainted {
            origin: point(left, bounds.top()),
            line: Some(line),
            cursor,
            selection,
        }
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
        let focus = self.input.read(cx).parts().focus.clone();
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        let Some(line) = pre.line.take() else { return };
        // The moved line is cut off at the field's edges.
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            if let Some(selection) = pre.selection.take() {
                window.paint_quad(selection);
            }
            let _ = line.paint(
                pre.origin,
                window.line_height(),
                gpui::TextAlign::Left,
                None,
                window,
                cx,
            );
            if focus.is_focused(window)
                && let Some(cursor) = pre.cursor.take()
            {
                window.paint_quad(cursor);
            }
        });
        self.input.update(cx, |input, _| {
            let (_, painted, shape) = input.parts_mut();
            painted.set_bounds(bounds);
            if let Some(painted_line) = shape.line_mut() {
                painted_line.record(line);
            }
        });
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let host = host(cx);
        let colors = host
            .as_ref()
            .map_or_else(FieldColors::default, |h| h.colors(window, cx));
        let parts = self.parts();
        let field = match parts.shape {
            // Several lines: a scroll container with the overlay bar, as tall as the frame around it.
            Shape::Area(area) => div().h_full().child(
                div()
                    .relative()
                    .size_full()
                    .child(
                        div()
                            .id(ElementId::View(cx.entity_id()))
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(area.scroll())
                            .child(AreaElement {
                                input: cx.entity(),
                                colors,
                            }),
                    )
                    .child(Scrollbar::new(
                        "scrollbar",
                        area.scroll(),
                        Axis::Vertical,
                        colors.scrollbar,
                    )),
            ),
            Shape::Line(_) => div().items_center().child(TextElement {
                input: cx.entity(),
                colors,
            }),
            Shape::Paragraph(_) => div().child(ParagraphElement {
                input: cx.entity(),
                colors,
            }),
        };
        field
            .flex()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .key_context(super::KEY_CONTEXT)
            .track_focus(parts.focus)
            .cursor(CursorStyle::IBeam)
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::right_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .children(
                self.menu()
                    .map(|open| PopupMenu::placed(&open.menu, Placement::At(open.at), cx)),
            )
    }
}

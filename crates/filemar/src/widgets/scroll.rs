//! filemar's scroll areas: maynard's `gpui_scroll_area` (a thin overlay scroll bar, shown only when the content is
//! longer than the area, draggable, or the look's own with arrows; a control that gets the focus by keyboard is scrolled
//! into view through every area around it) in the palette's colors.

use filemar_ui_base::axis::Axis;
use filemar_ui_base::geom::Rect;
use filemar_ui_base::scroll_bar::{BarEnd, ChannelBar};
use filemar_ui_base::theme::look::ScrollForm;
use filemar_ui_base::theme::{self, Palette, mix};
use gpui::{App, ElementId, ScrollHandle, Styled as _, Window, px};
use gpui_scroll_area::{BarDrawing, BarParts, ScrollArea, ScrollAxes, ScrollbarStyle, Thumb, scroll_area};

/// How every scroll bar is drawn.
pub(crate) fn style(p: &Palette) -> ScrollbarStyle {
    match p.look.sizes().scroll {
        ScrollForm::Overlay(form) => {
            let thumb = |share, width| Thumb { color: mix(p.layer, p.text, share).into(), width, radius: form.radius };
            ScrollbarStyle::Overlay { rest: thumb(0.35, form.width), active: thumb(0.55, form.active_width) }
        }
        ScrollForm::Channel { breadth, arrow } => ScrollbarStyle::Drawn(BarDrawing::new(breadth, arrow, paint_channel)),
    }
}

fn paint_channel(parts: &BarParts, window: &mut Window, cx: &mut App) {
    let p = theme::palette(theme::chosen(cx), window, cx);
    let bar = ChannelBar {
        axis: match parts.axis {
            gpui::Axis::Horizontal => Axis::Horizontal,
            gpui::Axis::Vertical => Axis::Vertical,
        },
        start_arrow: Rect::from_bounds(parts.start_arrow),
        end_arrow: Rect::from_bounds(parts.end_arrow),
        track: Rect::from_bounds(parts.track),
        thumb: Some(Rect::from_bounds(parts.thumb)),
        held: parts.held.map(|end| match end {
            gpui_scroll_area::BarEnd::Start => BarEnd::Start,
            gpui_scroll_area::BarEnd::End => BarEnd::End,
        }),
    };
    bar.paint(p, window, cx);
}

/// A column that scrolls vertically, tracked by `handle`; give it a bounded height (`flex_1().min_h_0()` in a
/// column, or `max_h`). Its children sit directly in the scrolling element, so
/// [`ScrollHandle::scroll_to_top_of_item`] finds each one by its index.
pub(crate) fn scroll_y(id: impl Into<ElementId>, handle: &ScrollHandle, p: &Palette) -> ScrollArea {
    scroll_area(id, handle, ScrollAxes::Vertical, style(p)).flex().flex_col().pr(px(room(p)))
}

/// What the content leaves free for the scroll bar, with some space before it (0: the bar lies over the content).
pub(crate) fn room(p: &Palette) -> f32 {
    /// The space before the bar, as a share of the bar.
    const BEFORE: f32 = 0.5;
    p.look.sizes().scroll.reserved() * (1.0 + BEFORE)
}

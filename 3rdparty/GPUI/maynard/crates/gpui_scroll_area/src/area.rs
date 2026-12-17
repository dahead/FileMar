//! The scroll area ([`ScrollArea`]): an element that scrolls its children on the axes it is given, draws an overlay
//! scroll bar on each, and moves a target sent out from the focused element into view.

use super::axes::ScrollAxes;
use super::bar::{Scrollbar, ScrollbarColors};
use super::reveal::Reveal;
use gpui::{
    AnyElement, App, Axis, Div, ElementId, InteractiveElement, Interactivity, IntoElement,
    ParentElement, RenderOnce, ScrollHandle, Stateful, StatefulInteractiveElement, StyleRefinement,
    Styled, Window, div,
};

/// Children that scroll along `axes`, tracked by `handle`, with an overlay scroll bar in `colors` on each axis that
/// needs one. Style it like a `div`: it needs a bounded size on the axes it scrolls (`flex_1().min_h_0()` in a
/// column, or `max_h`). The children sit directly in the scrolling element, so
/// [`ScrollHandle::scroll_to_top_of_item`] finds each one by its index.
pub fn scroll_area(
    id: impl Into<ElementId>,
    handle: &ScrollHandle,
    axes: ScrollAxes,
    colors: ScrollbarColors,
) -> ScrollArea {
    ScrollArea {
        content: div().id(id),
        handle: handle.clone(),
        axes,
        colors,
    }
}

/// See [`scroll_area`].
#[derive(IntoElement)]
pub struct ScrollArea {
    content: Stateful<Div>,
    handle: ScrollHandle,
    axes: ScrollAxes,
    colors: ScrollbarColors,
}

impl ScrollArea {
    /// The id of the bar along `axis`, unique inside the area.
    fn bar_id(axis: Axis) -> ElementId {
        match axis {
            Axis::Vertical => "vertical-scrollbar".into(),
            Axis::Horizontal => "horizontal-scrollbar".into(),
        }
    }
}

impl RenderOnce for ScrollArea {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let ScrollArea {
            content,
            handle,
            axes,
            colors,
        } = self;
        let bars = axes.axes().map(|axis| {
            Scrollbar::new(Self::bar_id(axis), &handle, axis, colors)
                .sharing_corner(axes.shares_corner())
        });
        let revealing = handle.clone();
        axes.overflow(content)
            .track_scroll(&handle)
            .on_action(move |reveal: &Reveal, window, cx| {
                reveal.pass(&revealing, axes, window);
                cx.propagate();
            })
            .children(bars)
    }
}

impl InteractiveElement for ScrollArea {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.content.interactivity()
    }
}

impl StatefulInteractiveElement for ScrollArea {}

impl Styled for ScrollArea {
    fn style(&mut self) -> &mut StyleRefinement {
        self.content.style()
    }
}

impl ParentElement for ScrollArea {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.content.extend(elements);
    }
}

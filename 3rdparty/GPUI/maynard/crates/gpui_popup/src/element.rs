//! The popup element ([`popup`]): it lies over the element that opens the popup, reads that element's bounds while
//! the frame is prepared, places its content by the [`Placement`] inside the [`PopupArea`] and draws it later, on
//! its [`Layer`].

use super::{Layer, Placement, PopupArea};
use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, Length, Pixels, Position, Style, Window, point,
};

/// `content` as a popup of the element it is a child of: placed by `placement` beside that element or at a window
/// position, and drawn on `layer` over everything drawn earlier. The popup element fills its parent without taking
/// room in its layout, so the parent's bounds in this frame are what a [`Placement::Beside`] goes by.
pub fn popup(placement: Placement, layer: Layer, content: impl IntoElement) -> Popup {
    Popup {
        placement,
        layer,
        content: Some(content.into_any_element()),
    }
}

/// A popup and where it goes; made by [`popup`].
pub struct Popup {
    placement: Placement,
    layer: Layer,
    /// Taken when it is handed on to be drawn later.
    content: Option<AnyElement>,
}

impl Element for Popup {
    /// The content's layout.
    type RequestLayoutState = Option<LayoutId>;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let content = self
            .content
            .as_mut()
            .map(|content| content.request_layout(window, cx));
        // The content keeps the size it asks for, at the parent's top left, until it is placed.
        let holder = window.request_layout(
            Style {
                position: Position::Absolute,
                ..Style::default()
            },
            content,
            cx,
        );
        let mut over_parent = Style {
            position: Position::Absolute,
            ..Style::default()
        };
        over_parent.inset.top = Length::Definite(Pixels::ZERO.into());
        over_parent.inset.right = Length::Definite(Pixels::ZERO.into());
        over_parent.inset.bottom = Length::Definite(Pixels::ZERO.into());
        over_parent.inset.left = Length::Definite(Pixels::ZERO.into());
        (window.request_layout(over_parent, [holder], cx), content)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        trigger: Bounds<Pixels>,
        content_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        _cx: &mut App,
    ) {
        let (Some(layout), Some(content)) = (*content_layout, self.content.take()) else {
            return;
        };
        let laid_out = window.layout_bounds(layout);
        let area = PopupArea::of(window).bounds();
        let origin = self.placement.origin(trigger, laid_out.size, area);
        let shift = origin - laid_out.origin;
        let offset = window.element_offset() + point(shift.x.round(), shift.y.round());
        window.defer_draw(content, offset, self.layer.priority(), None);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _content_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Align, Beside, EDGE_MARGIN, Side};
    use gpui::{
        Context, Point, Render, TestAppContext, VisualTestContext, div, prelude::*, px, size,
    };

    /// A button at `button` with a popup 200 × 300 px placed by `placement`.
    struct Opener {
        button: Point<Pixels>,
        placement: Placement,
    }

    impl Render for Opener {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let content = div()
                .debug_selector(|| "POPUP".into())
                .w(px(200.))
                .h(px(300.));
            div().size_full().child(
                div()
                    .absolute()
                    .left(self.button.x)
                    .top(self.button.y)
                    .w(px(100.))
                    .h(px(24.))
                    .child(popup(self.placement, Layer::WINDOW.popup(), content)),
            )
        }
    }

    fn popup_bounds(
        button: Point<Pixels>,
        placement: Placement,
        cx: &mut TestAppContext,
    ) -> Bounds<Pixels> {
        let window = cx.open_window(size(px(800.), px(600.)), |_, _| Opener {
            button,
            placement,
        });
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();
        cx.debug_bounds("POPUP").expect("the popup was drawn")
    }

    fn below() -> Placement {
        Placement::Beside(Beside {
            side: Side::Below,
            align: Align::Start,
            gap: px(2.),
        })
    }

    #[gpui::test]
    fn a_popup_beside_its_opener_goes_by_the_openers_bounds_in_this_frame(cx: &mut TestAppContext) {
        let bounds = popup_bounds(point(px(50.), px(100.)), below(), cx);
        assert_eq!(bounds.origin, point(px(50.), px(126.)));
        assert_eq!(bounds.size, size(px(200.), px(300.)));
    }

    #[gpui::test]
    fn a_popup_without_room_below_opens_above(cx: &mut TestAppContext) {
        let bounds = popup_bounds(point(px(50.), px(500.)), below(), cx);
        assert_eq!(bounds.origin, point(px(50.), px(198.)));
    }

    #[gpui::test]
    fn a_popup_at_a_point_stays_off_the_window_edges(cx: &mut TestAppContext) {
        let at = Placement::At(point(px(700.), px(500.)));
        let bounds = popup_bounds(point(px(0.), px(0.)), at, cx);
        assert_eq!(
            bounds.origin,
            point(px(600.) - EDGE_MARGIN, px(300.) - EDGE_MARGIN)
        );
    }
}

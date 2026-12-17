//! Scroll areas drawn in a test window: a target sent from the focused element moves every area around it, and the
//! scroll bar answers the pointer.

use super::{RevealTarget, ScrollAxes, ScrollbarColors, scroll_area, scrolled_into_view};
use gpui::{
    Axis, Context, FocusHandle, InteractiveElement as _, IntoElement, Modifiers, MouseButton,
    ParentElement as _, Render, ScrollHandle, Styled as _, TestAppContext, VisualTestContext,
    Window, canvas, div, point, px, size,
};
use std::cell::Cell;
use std::rc::Rc;

#[test]
fn a_target_is_moved_into_view_by_the_smallest_scroll_with_a_margin() {
    // Below the view: its end lands a margin above the view's end.
    assert_eq!(scrolled_into_view(0., 150., 20., 100., 500.), -78.);
    // Above the view: its start lands a margin below the view's start.
    assert_eq!(scrolled_into_view(-200., -30., 20., 100., 500.), -162.);
    // Already shown: no move.
    assert_eq!(scrolled_into_view(-40., 30., 20., 100., 500.), -40.);
    // Longer than the view: its start shows, with no margin.
    assert_eq!(scrolled_into_view(0., 300., 200., 100., 500.), -300.);
    // Never past the content's end.
    assert_eq!(scrolled_into_view(0., 480., 20., 100., 300.), -300.);
}

#[test]
fn an_area_scrolls_only_along_its_own_axes() {
    assert!(ScrollAxes::Vertical.axes().eq([Axis::Vertical]));
    assert!(ScrollAxes::Horizontal.axes().eq([Axis::Horizontal]));
    assert!(
        ScrollAxes::Both
            .axes()
            .eq([Axis::Vertical, Axis::Horizontal])
    );
}

/// A vertical area 100 px high around 250 px of space, an inner area 100 px high and 100 px below it. In the inner
/// one, 250 px down, a focusable row 20 px high that sends itself out while it is drawn, once asked to.
struct Nested {
    outer: ScrollHandle,
    inner: ScrollHandle,
    row: FocusHandle,
    send: Rc<Cell<bool>>,
}

impl Render for Nested {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let send = self.send.clone();
        let row = div()
            .id("row")
            .h(px(20.))
            .flex_none()
            .track_focus(&self.row)
            .child(
                canvas(
                    move |bounds, window, cx| {
                        if send.take() {
                            RevealTarget::drawn_at(bounds, window).reveal(window, cx);
                        }
                    },
                    |_, _, _, _| {},
                )
                .size_full(),
            );
        let inner = scroll_area(
            "inner",
            &self.inner,
            ScrollAxes::Vertical,
            ScrollbarColors::default(),
        )
        .flex()
        .flex_col()
        .flex_none()
        .h(px(100.))
        .child(div().h(px(250.)).flex_none())
        .child(row)
        .child(div().h(px(50.)).flex_none());
        div().size_full().child(
            scroll_area(
                "outer",
                &self.outer,
                ScrollAxes::Vertical,
                ScrollbarColors::default(),
            )
            .flex()
            .flex_col()
            .w(px(200.))
            .h(px(100.))
            .child(div().h(px(250.)).flex_none())
            .child(inner)
            .child(div().h(px(100.)).flex_none()),
        )
    }
}

fn open(cx: &mut TestAppContext) -> (gpui::Entity<Nested>, VisualTestContext) {
    let window = cx.open_window(size(px(400.), px(300.)), |_, cx| Nested {
        outer: ScrollHandle::new(),
        inner: ScrollHandle::new(),
        row: cx.focus_handle(),
        send: Rc::default(),
    });
    let nested = window.root(cx).expect("the window's view");
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    let row = nested.read_with(&cx, |nested, _| nested.row.clone());
    cx.update(|window, cx| window.focus(&row, cx));
    cx.run_until_parked();
    (nested, cx)
}

#[gpui::test]
fn a_target_moves_the_inner_area_and_then_the_outer_one(cx: &mut TestAppContext) {
    let (nested, mut cx) = open(cx);
    nested.update(&mut cx, |nested, cx| {
        nested.send.set(true);
        cx.notify();
    });
    cx.run_until_parked();
    nested.read_with(&cx, |nested, _| {
        // The row's end lands 8 px above the inner view's end: 250 + 20 - 100 + 8.
        assert_eq!(nested.inner.offset().y, px(-178.));
        // The inner area shows the row 72 px down, so the outer one brings 250 + 72 + 20 to 8 px above its end.
        assert_eq!(nested.outer.offset().y, px(-250.));
    });
}

#[gpui::test]
fn a_target_drawn_outside_the_areas_moves_none_of_them(cx: &mut TestAppContext) {
    let (nested, mut cx) = open(cx);
    // Drawn on a deferred layer: clipped by the window, not by the areas it lies over.
    cx.update(|window, cx| {
        let whole = window.bounds();
        let bounds = gpui::Bounds::new(point(px(10.), px(250.)), size(px(50.), px(20.)));
        RevealTarget::new(bounds, gpui::Bounds::new(point(px(0.), px(0.)), whole.size))
            .reveal(window, cx);
    });
    cx.run_until_parked();
    nested.read_with(&cx, |nested, _| {
        assert_eq!(nested.inner.offset().y, px(0.));
        assert_eq!(nested.outer.offset().y, px(0.));
    });
}

#[gpui::test]
fn a_press_beside_the_thumb_moves_it_there(cx: &mut TestAppContext) {
    let (nested, mut cx) = open(cx);
    // At the lower end of the outer area's bar: the thumb's middle goes there, which is past the end.
    let at = point(px(195.), px(95.));
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    nested.read_with(&cx, |nested, _| {
        assert_eq!(nested.outer.offset().y, -nested.outer.max_offset().y);
        assert_eq!(nested.outer.max_offset().y, px(350.));
    });
}

//! Focus in a test window: Tab inside a trap, giving the focus back, and moving into view what a navigation key
//! reached.

use super::navigation::NavigationKey;
use super::{FocusRing, FocusTrap, PreviousFocus, Restored, TabDirection, control, init};
use gpui::{
    Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, Keystroke,
    ParentElement as _, Render, ScrollHandle, Styled as _, TestAppContext, VisualTestContext,
    Window, div, px, size,
};
use gpui_scroll_area::{ScrollAxes, ScrollbarColors, scroll_area};

#[test]
fn navigation_keys_are_read_once_from_the_keystroke() {
    let key =
        |text: &'static str| NavigationKey::of(&Keystroke::parse(text).ok().expect("a keystroke"));
    assert_eq!(key("tab"), Some(NavigationKey::Tab(TabDirection::Forward)));
    assert_eq!(
        key("shift-tab"),
        Some(NavigationKey::Tab(TabDirection::Backward))
    );
    assert_eq!(key("pagedown"), Some(NavigationKey::PageDown));
    assert_eq!(key("home"), Some(NavigationKey::Home));
    // Other modifiers make it a shortcut, Shift on an arrow a selection.
    assert_eq!(key("ctrl-tab"), None);
    assert_eq!(key("alt-down"), None);
    assert_eq!(key("shift-down"), None);
    assert_eq!(key("a"), None);
    assert_eq!(
        TabDirection::of(&Keystroke::parse("shift-tab").ok().expect("a keystroke")),
        Some(TabDirection::Backward)
    );
}

/// A control `outside` the dialog, then the dialog: a trap around an area 100 px high, which scrolls a control at
/// its top (`first`) and one 250 px further down (`last`), out of view.
struct Dialog {
    outside: FocusHandle,
    first: FocusHandle,
    last: FocusHandle,
    trap: FocusTrap,
    area: ScrollHandle,
}

fn button(id: &'static str, focus: &FocusHandle) -> impl IntoElement {
    let ring = FocusRing::new(gpui::black(), px(4.));
    control(id, div().id(id).h(px(20.)).flex_none(), ring).focus_handle(focus)
}

impl Render for Dialog {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let area = scroll_area(
            "area",
            &self.area,
            ScrollAxes::Vertical,
            ScrollbarColors::default(),
        )
        .flex()
        .flex_col()
        .h(px(100.))
        .child(button("first", &self.first))
        .child(div().h(px(250.)).flex_none())
        .child(button("last", &self.last));
        div()
            .size_full()
            .child(button("outside", &self.outside))
            .child(self.trap.around(div().id("dialog")).child(area))
    }
}

fn open(cx: &mut TestAppContext) -> (Entity<Dialog>, VisualTestContext) {
    cx.update(init);
    let window = cx.open_window(size(px(400.), px(300.)), |_, cx| Dialog {
        outside: cx.focus_handle().tab_stop(true),
        first: cx.focus_handle().tab_stop(true),
        last: cx.focus_handle().tab_stop(true),
        trap: FocusTrap::new(cx),
        area: ScrollHandle::new(),
    });
    let dialog = window.root(cx).expect("the window's view");
    let cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    (dialog, cx)
}

fn focus(dialog: &Entity<Dialog>, which: fn(&Dialog) -> &FocusHandle, cx: &mut VisualTestContext) {
    let focus = dialog.read_with(cx, |dialog, _| which(dialog).clone());
    cx.update(|window, cx| window.focus(&focus, cx));
    cx.run_until_parked();
}

fn has_focus(
    dialog: &Entity<Dialog>,
    which: fn(&Dialog) -> &FocusHandle,
    cx: &mut VisualTestContext,
) -> bool {
    let focus = dialog.read_with(cx, |dialog, _| which(dialog).clone());
    cx.update(|window, _| focus.is_focused(window))
}

fn scrolled(dialog: &Entity<Dialog>, cx: &VisualTestContext) -> gpui::Pixels {
    dialog.read_with(cx, |dialog, _| dialog.area.offset().y)
}

#[gpui::test]
fn tab_and_shift_tab_never_leave_the_trap(cx: &mut TestAppContext) {
    let (dialog, mut cx) = open(cx);
    focus(&dialog, |d| &d.first, &mut cx);
    cx.simulate_keystrokes("tab");
    assert!(has_focus(&dialog, |d| &d.last, &mut cx));
    // Past the last stop: round to the first, not out to the control before the dialog.
    cx.simulate_keystrokes("tab");
    assert!(has_focus(&dialog, |d| &d.first, &mut cx));
    cx.simulate_keystrokes("shift-tab");
    assert!(has_focus(&dialog, |d| &d.last, &mut cx));
}

#[gpui::test]
fn the_host_hands_tab_to_the_trap_when_nothing_is_focused(cx: &mut TestAppContext) {
    let (dialog, mut cx) = open(cx);
    cx.update(|window, cx| {
        assert!(window.focused(cx).is_none());
        let trap = dialog.read(cx).trap.clone();
        trap.step(TabDirection::Forward, window, cx);
    });
    assert!(has_focus(&dialog, |d| &d.first, &mut cx));
}

#[gpui::test]
fn a_trap_without_a_reachable_stop_takes_the_focus_itself(cx: &mut TestAppContext) {
    cx.update(init);
    struct Empty {
        outside: FocusHandle,
        trap: FocusTrap,
    }
    impl Render for Empty {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .child(button("outside", &self.outside))
                .child(self.trap.around(div().id("dialog")).h(px(50.)))
        }
    }
    let window = cx.open_window(size(px(400.), px(300.)), |_, cx| Empty {
        outside: cx.focus_handle().tab_stop(true),
        trap: FocusTrap::new(cx),
    });
    let empty = window.root(cx).expect("the window's view");
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    cx.update(|window, cx| {
        let trap = empty.read(cx).trap.clone();
        trap.step(TabDirection::Forward, window, cx);
        assert!(trap.focus_handle().is_focused(window));
    });
    // Tab on the trap itself keeps it there.
    cx.simulate_keystrokes("tab");
    cx.update(|window, cx| assert!(empty.read(cx).trap.focus_handle().is_focused(window)));
}

#[gpui::test]
fn the_focus_goes_back_to_the_element_that_had_it_on_opening(cx: &mut TestAppContext) {
    let (dialog, mut cx) = open(cx);
    focus(&dialog, |d| &d.outside, &mut cx);
    let previous = cx.update(|window, cx| PreviousFocus::remember(window, cx));
    focus(&dialog, |d| &d.first, &mut cx);
    let trap = dialog.read_with(&cx, |d, _| d.trap.focus_handle().clone());
    let restored = cx.update(|window, cx| previous.restore(&trap, window, cx));
    assert_eq!(restored, Restored::Back);
    assert!(has_focus(&dialog, |d| &d.outside, &mut cx));
}

#[gpui::test]
fn a_focus_moved_out_of_the_closing_element_stays_where_it_is(cx: &mut TestAppContext) {
    let (dialog, mut cx) = open(cx);
    let previous = cx.update(|window, cx| PreviousFocus::remember(window, cx));
    let trap = dialog.read_with(&cx, |d, _| d.trap.focus_handle().clone());
    // Nothing had the focus on opening: the caller decides.
    focus(&dialog, |d| &d.first, &mut cx);
    let restored = cx.update(|window, cx| previous.restore(&trap, window, cx));
    assert_eq!(restored, Restored::Gone);
    // An answer gave the focus to something outside the dialog: it keeps it.
    focus(&dialog, |d| &d.outside, &mut cx);
    let restored = cx.update(|window, cx| previous.restore(&trap, window, cx));
    assert_eq!(restored, Restored::Elsewhere);
    assert!(has_focus(&dialog, |d| &d.outside, &mut cx));
}

#[gpui::test]
fn a_control_reached_by_tab_is_moved_into_view(cx: &mut TestAppContext) {
    let (dialog, mut cx) = open(cx);
    focus(&dialog, |d| &d.first, &mut cx);
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    assert!(has_focus(&dialog, |d| &d.last, &mut cx));
    // The last control comes to the area's end: the margin would ask for more than the 190 px it scrolls.
    assert_eq!(scrolled(&dialog, &cx), px(-190.));
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    assert_eq!(scrolled(&dialog, &cx), px(0.));
}

#[gpui::test]
fn a_focus_change_from_the_program_moves_nothing(cx: &mut TestAppContext) {
    let (dialog, mut cx) = open(cx);
    // Keyboard input first, so the last input was the keyboard when the program moves the focus.
    cx.simulate_keystrokes("a");
    focus(&dialog, |d| &d.last, &mut cx);
    cx.run_until_parked();
    assert_eq!(scrolled(&dialog, &cx), px(0.));
}

/// An outer trap with a stop, and inside it an inner trap with two: Tab in the inner one stays there.
struct Nested {
    outer: FocusTrap,
    inner: FocusTrap,
    outer_stop: FocusHandle,
    inner_stops: [FocusHandle; 2],
}

impl Render for Nested {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let inner = self
            .inner
            .around(div().id("inner"))
            .child(button("inner-a", &self.inner_stops[0]))
            .child(button("inner-b", &self.inner_stops[1]));
        self.outer
            .around(div().id("outer"))
            .size_full()
            .child(button("outer-stop", &self.outer_stop))
            .child(inner)
    }
}

#[gpui::test]
fn the_innermost_trap_holding_the_focus_keeps_tab(cx: &mut TestAppContext) {
    cx.update(init);
    let window = cx.open_window(size(px(400.), px(300.)), |_, cx| Nested {
        outer: FocusTrap::new(cx),
        inner: FocusTrap::new(cx),
        outer_stop: cx.focus_handle().tab_stop(true),
        inner_stops: [
            cx.focus_handle().tab_stop(true),
            cx.focus_handle().tab_stop(true),
        ],
    });
    let nested = window.root(cx).expect("the window's view");
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    let [a, b] = nested.read_with(&cx, |n, _| n.inner_stops.clone());
    cx.update(|window, cx| window.focus(&b, cx));
    cx.simulate_keystrokes("tab");
    cx.update(|window, _| assert!(a.is_focused(window)));
    cx.simulate_keystrokes("shift-tab");
    cx.update(|window, _| assert!(b.is_focused(window)));
}

//! Keyboard focus for the shared controls (Fluent 2, Windows dialogs). Buttons, check boxes, radio buttons, chips,
//! links and drop-downs are [`Control`]s: Tab stops that take the focus when clicked and show a focus ring only after
//! keyboard input. A push button is clicked by Enter or Space (GPUI turns the key's release into a click); a check
//! box or radio button by Space only – Enter there is the dialog's default button, as in Windows dialogs
//! ([`dialog_keys`]). Tab and Shift+Tab move through the controls and text fields of the open dialog and never
//! leave it. A control or text field that gets the focus by keyboard inside a scroll area is scrolled into view
//! ([`reveal_listener`]).

use crate::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, App, BorderStyle, Bounds, Div, ElementId, FocusHandle, GlobalElementId, Hsla, InspectorElementId,
    InteractiveElement, Interactivity, IntoElement, KeyDownEvent, LayoutId, ParentElement, Pixels, ScrollHandle,
    Stateful, StatefulInteractiveElement, StyleRefinement, Styled, Window, point, px,
};
use std::cell::Cell;

/// Key context of a focused push button (Enter clicks it instead of the dialog's default button).
const BUTTON: &str = "Button";
/// Key context of a focused check box or radio button (Space toggles it, Enter is the default button).
const TOGGLE: &str = "Toggle";
/// Key context of a modal dialog: Tab stays inside it.
pub const DIALOG: &str = "Dialog";
/// Room left between a revealed control and the edge of its scroll area.
const REVEAL_MARGIN: f32 = 8.0;
/// Width of the focus ring and its distance from the control.
const RING: f32 = 2.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Enter and Space click it.
    Button,
    /// Space clicks it; Enter belongs to the dialog.
    Toggle,
}

/// A control that can have the keyboard focus: the wrapped element with a focus handle of its own (kept across
/// frames), its key context and the focus ring. Chain it like the element it wraps.
pub struct Control {
    id: ElementId,
    inner: Option<Stateful<Div>>,
    kind: Kind,
    /// A Tab stop (not: disabled, or a bar of the main window that must not take the list's focus).
    stop: bool,
    ring: Hsla,
    focus: Option<FocusHandle>,
}

/// Focus state of a control across frames.
struct State {
    focus: FocusHandle,
    /// Focused in the last frame: a control that just got the focus by keyboard is revealed once.
    was_focused: bool,
}

/// `inner` (with the element id `id`) as a focusable control of `kind`.
pub fn control(id: ElementId, inner: Stateful<Div>, kind: Kind, p: &Palette) -> Control {
    Control { id, inner: Some(inner), kind, stop: true, ring: p.text.into(), focus: None }
}

impl Control {
    /// Not a Tab stop and no focus by click: a disabled control, or one in a bar of the main window whose click
    /// must leave the keyboard focus where it is (the file list).
    pub fn passive(mut self) -> Self {
        self.stop = false;
        self
    }

    /// Takes the focus with the caller's `focus` instead of a handle of its own: one Tab stop that moves between the
    /// items of a list (the others are [`Control::passive`]).
    pub fn focus_handle(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    fn inner(&mut self) -> &mut Stateful<Div> {
        self.inner.as_mut().expect("a control is built before it is laid out")
    }
}

impl InteractiveElement for Control {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.inner().interactivity()
    }
}

impl StatefulInteractiveElement for Control {}

impl Styled for Control {
    fn style(&mut self) -> &mut StyleRefinement {
        self.inner().style()
    }
}

impl ParentElement for Control {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.inner().extend(elements);
    }
}

impl IntoElement for Control {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl gpui::Element for Control {
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, AnyElement) {
        let mut inner = self.inner.take().expect("a control is laid out once");
        if self.stop
            && let Some(id) = id
        {
            let focus = match self.focus.take() {
                Some(focus) => focus,
                None => window.with_element_state(id, |state: Option<State>, _| {
                    let state =
                        state.unwrap_or_else(|| State { focus: cx.focus_handle().tab_stop(true), was_focused: false });
                    (state.focus.clone(), state)
                }),
            };
            let context = if self.kind == Kind::Button { BUTTON } else { TOGGLE };
            inner = inner.track_focus(&focus).key_context(context);
            self.focus = Some(focus);
        }
        let mut element = inner.into_any_element();
        (element.request_layout(window, cx), element)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        element: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        element.prepaint(window, cx);
        let (Some(focus), Some(id)) = (&self.focus, id) else { return };
        let focused = focus.is_focused(window);
        window.with_element_state(id, |state: Option<State>, window| {
            let mut state = state.unwrap_or_else(|| State { focus: focus.clone(), was_focused: false });
            reveal_on_focus(focused, &mut state.was_focused, bounds, window);
            ((), state)
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        element: &mut AnyElement,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        element.paint(window, cx);
        if self.focus.as_ref().is_some_and(|f| f.is_focused(window)) && window.last_input_was_keyboard() {
            let ring = bounds.dilate(px(RING));
            let radius = px(m::RADIUS_CONTROL as f32 + RING);
            window.paint_quad(gpui::quad(
                ring,
                radius,
                gpui::transparent_black(),
                px(RING),
                self.ring,
                BorderStyle::Solid,
            ));
        }
    }
}

/// A control or text field that got the focus by keyboard, waiting for its scroll area to reveal it: its bounds
/// and the content mask it was drawn in (which tells the scroll area it belongs to).
#[derive(Clone, Copy)]
struct Reveal {
    target: Bounds<Pixels>,
    mask: Bounds<Pixels>,
}

thread_local! {
    static REVEAL: Cell<Option<Reveal>> = const { Cell::new(None) };
}

/// Call while prepainting a focusable element at `bounds`: when it has just got the focus by keyboard, the scroll
/// area around it moves it into view (once; the user may scroll it away again).
pub fn reveal_on_focus(focused: bool, was_focused: &mut bool, bounds: Bounds<Pixels>, window: &Window) {
    if focused && !*was_focused && window.last_input_was_keyboard() {
        REVEAL.set(Some(Reveal { target: bounds, mask: window.content_mask().bounds }));
    }
    *was_focused = focused;
}

/// For `Div::on_children_prepainted` of a scroll area tracked by `handle`: scrolls a control inside it that has
/// just got the focus by keyboard into view.
pub fn reveal_listener(handle: ScrollHandle) -> impl Fn(Vec<Bounds<Pixels>>, &mut Window, &mut App) + 'static {
    move |_, window, cx| {
        let Some(reveal) = REVEAL.get() else { return };
        let view = handle.bounds();
        // The control was clipped by this area (its mask lies inside it): it is this area's to reveal.
        let inside = reveal.mask.top() >= view.top() - px(1.0) && reveal.mask.bottom() <= view.bottom() + px(1.0);
        if !inside || view.size.height <= px(0.0) {
            return;
        }
        REVEAL.set(None);
        let offset = handle.offset();
        let y = scrolled_into_view(
            f32::from(offset.y),
            f32::from(reveal.target.top() - view.top()),
            f32::from(reveal.target.size.height),
            f32::from(view.size.height),
            f32::from(handle.max_offset().y),
        );
        if y != f32::from(offset.y) {
            handle.set_offset(point(offset.x, px(y)));
            crate::anim::request_frame(window, cx);
        }
    }
}

/// The scroll offset (0 or below, as GPUI counts it) that shows a target `top` below the area's top edge (at the
/// current `offset`) and `height` tall in an area `view` tall: the smallest move, with a margin; a target taller
/// than the area shows its top.
pub(super) fn scrolled_into_view(offset: f32, top: f32, height: f32, view: f32, max: f32) -> f32 {
    let margin = REVEAL_MARGIN.min((view - height).max(0.0) / 2.0);
    let moved = if top < margin || height > view {
        offset - top + margin
    } else if top + height > view - margin {
        offset - (top + height - view + margin)
    } else {
        offset
    };
    moved.clamp(-max.max(0.0), 0.0)
}

/// A modal dialog's keys, for its outermost element: Tab and Shift+Tab move the focus through its controls and text
/// fields without leaving it, and Enter on a focused check box or radio button is left to the dialog's default
/// button (no click of the control).
pub fn dialog_keys<E: InteractiveElement>(element: E) -> E {
    element
        .key_context(DIALOG)
        .capture_key_down(|e: &KeyDownEvent, window, _| {
            if e.keystroke.key == "enter" && has_context(window, TOGGLE) {
                window.prevent_default();
            }
        })
        .on_key_down(|e: &KeyDownEvent, window, cx| {
            let m = e.keystroke.modifiers;
            if e.keystroke.key == "tab" && !m.control && !m.alt && !m.platform {
                cx.stop_propagation();
                cycle(m.shift, window, cx);
            }
        })
}

/// Moves the focus to the next (`back`: previous) Tab stop of the open dialog, wrapping around inside it.
pub fn cycle(back: bool, window: &mut Window, cx: &mut App) {
    let start = window.focused(cx);
    // GPUI's Tab order covers the whole window: walk on until the focus is inside the dialog again.
    for _ in 0..512 {
        if back {
            window.focus_prev(cx);
        } else {
            window.focus_next(cx);
        }
        if has_context(window, DIALOG) {
            return;
        }
    }
    if let Some(start) = start {
        window.focus(&start, cx);
    }
}

/// Enter goes to the focused push button: the dialog's own Enter (its default button) steps aside.
pub fn on_button(window: &Window) -> bool {
    has_context(window, BUTTON)
}

fn has_context(window: &Window, name: &str) -> bool {
    window.context_stack().iter().any(|c| c.contains(name))
}

#[cfg(test)]
mod tests {
    use super::{REVEAL_MARGIN, scrolled_into_view};

    #[test]
    fn a_focused_control_scrolls_into_view() {
        // Inside the area: no move.
        assert_eq!(scrolled_into_view(-100.0, 50.0, 30.0, 300.0, 1000.0), -100.0);
        // Below the bottom edge: just far enough up, with the margin.
        assert_eq!(scrolled_into_view(0.0, 400.0, 30.0, 300.0, 1000.0), -(130.0 + REVEAL_MARGIN));
        // Above the top edge: down to it, with the margin.
        assert_eq!(scrolled_into_view(-500.0, -60.0, 30.0, 300.0, 1000.0), -440.0 + REVEAL_MARGIN);
        // Never past the ends of the content.
        assert_eq!(scrolled_into_view(-990.0, 400.0, 30.0, 300.0, 1000.0), -1000.0);
        assert_eq!(scrolled_into_view(-5.0, -20.0, 30.0, 300.0, 1000.0), 0.0);
        // Taller than the area: its top is shown.
        assert_eq!(scrolled_into_view(0.0, 200.0, 400.0, 300.0, 1000.0), -200.0);
    }
}

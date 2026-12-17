//! A control that can have the keyboard focus: a button, check box, link or drop-down. It is a Tab stop, takes the
//! focus when clicked, shows a [`FocusRing`] only after keyboard input, and sends itself into view when a
//! navigation key reached it.

use crate::navigation::reveal_on_arrival;
use gpui::{
    AnyElement, App, BorderStyle, Bounds, Div, ElementId, FocusHandle, GlobalElementId, Hsla,
    InspectorElementId, InteractiveElement, Interactivity, IntoElement as _, LayoutId,
    ParentElement, Pixels, Stateful, StatefulInteractiveElement, StyleRefinement, Styled, Window,
    px,
};

/// The ring drawn around a control that has the keyboard focus: its color, and the corner radius of the control
/// it surrounds (the ring's own corners are rounded that much more).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FocusRing {
    color: Hsla,
    corner_radius: Pixels,
}

impl FocusRing {
    /// Width of the ring, and its distance from the control.
    pub const WIDTH: Pixels = px(2.);

    pub fn new(color: Hsla, corner_radius: Pixels) -> Self {
        Self {
            color,
            corner_radius,
        }
    }

    /// Draws the ring around a control at `bounds`.
    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        window.paint_quad(gpui::quad(
            bounds.dilate(Self::WIDTH),
            self.corner_radius + Self::WIDTH,
            gpui::transparent_black(),
            Self::WIDTH,
            self.color,
            BorderStyle::Solid,
        ));
    }
}

/// How a control takes the keyboard focus.
enum Stop {
    /// A Tab stop with a focus handle of its own, kept across frames.
    Own,
    /// A Tab stop with the caller's focus handle: one stop that moves between the items of a list.
    Shared(FocusHandle),
    /// No Tab stop and no focus by click: a disabled control, or one whose click must leave the focus where it is.
    Passive,
}

/// `inner`, whose element id is `id`, as a focusable control drawing `ring` while it has the focus by keyboard.
/// Chain it like the element it wraps; a key context chained onto it is active while it has the focus.
pub fn control(id: impl Into<ElementId>, inner: Stateful<Div>, ring: FocusRing) -> Control {
    Control {
        id: id.into(),
        inner: Some(inner),
        stop: Stop::Own,
        ring,
        focus: None,
    }
}

pub struct Control {
    id: ElementId,
    /// Taken while the control is laid out.
    inner: Option<Stateful<Div>>,
    stop: Stop,
    ring: FocusRing,
    /// The handle the control tracks in this frame, once laid out.
    focus: Option<FocusHandle>,
}

impl Control {
    /// Not a Tab stop and no focus by click.
    pub fn passive(mut self) -> Self {
        self.stop = Stop::Passive;
        self
    }

    /// Takes the focus with the caller's `focus` instead of a handle of its own: one Tab stop that moves between
    /// the items of a list (the others are [`Control::passive`]).
    pub fn focus_handle(mut self, focus: &FocusHandle) -> Self {
        self.stop = Stop::Shared(focus.clone());
        self
    }

    fn inner(&mut self) -> &mut Stateful<Div> {
        self.inner
            .as_mut()
            .expect("a control is built before it is laid out")
    }

    /// The handle to track this frame: the caller's, or the control's own from its state under `id`.
    fn handle(
        &self,
        id: &GlobalElementId,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<FocusHandle> {
        match &self.stop {
            Stop::Own => Some(
                window.with_element_state(id, |state: Option<FocusHandle>, _| {
                    let focus = state.unwrap_or_else(|| cx.focus_handle().tab_stop(true));
                    (focus.clone(), focus)
                }),
            ),
            Stop::Shared(focus) => Some(focus.clone()),
            Stop::Passive => None,
        }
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
        self.focus = id.and_then(|id| self.handle(id, window, cx));
        if let Some(focus) = &self.focus {
            inner = inner.track_focus(focus);
        }
        let mut element = inner.into_any_element();
        (element.request_layout(window, cx), element)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        element: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        element.prepaint(window, cx);
        if let Some(focus) = &self.focus {
            reveal_on_arrival(focus, bounds, window, cx);
        }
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
        if self.focus.as_ref().is_some_and(|f| f.is_focused(window))
            && window.last_input_was_keyboard()
        {
            self.ring.paint(bounds, window);
        }
    }
}

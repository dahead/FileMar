//! Looping indicators (work of unknown length: spinners, the busy bar) through filemar's frame limiter, instead of
//! GPUI's repeating animation, which asks for every frame at full rate: at 20 frames per second without a graphics
//! card ("Reduce motion: Automatic"), standing still with "Reduce motion: On". The phase comes from the shared
//! animation clock ([`super::now`]), so an indicator keeps its speed at any frame rate and needs no state.

use crate::shared::Shared;
use filemar_core::settings::{ReduceMotion, Settings};
use gpui::{AnyElement, App, Bounds, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels};
use gpui::{Element, Window};

/// The phase an indicator stands still at with "Reduce motion: On" (the busy bar's segment in the middle).
const STILL: f32 = 0.5;

/// The phase (0…1) of an indicator that repeats every `period` seconds, at time `now`; `None` when it stands
/// still ("Reduce motion: On").
pub fn phase(now: f64, period: f32, settings: &Settings) -> Option<f32> {
    if settings.reduce_motion == ReduceMotion::On || period <= 0.0 {
        return None;
    }
    Some((now / f64::from(period)).fract() as f32)
}

/// `element` shaped by `animator` with the phase (0…1) of a loop of `period` seconds; asks for frames only while it
/// is painted.
pub fn looping<E: IntoElement + 'static>(
    element: E,
    period: f32,
    animator: impl FnOnce(E, f32) -> E + 'static,
) -> Looping<E> {
    Looping { element: Some(element), period, animator: Some(Box::new(animator)) }
}

pub struct Looping<E> {
    element: Option<E>,
    period: f32,
    animator: Option<Box<dyn FnOnce(E, f32) -> E>>,
}

impl<E: IntoElement + 'static> IntoElement for Looping<E> {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl<E: IntoElement + 'static> Element for Looping<E> {
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, AnyElement) {
        let t = match phase(super::now(), self.period, &Shared::get(cx).settings) {
            Some(t) => {
                super::request_frame(window, cx);
                t
            }
            None => STILL,
        };
        let (element, animator) = (self.element.take(), self.animator.take());
        let element = element.expect("laid out once");
        let mut element = animator.expect("laid out once")(element, t).into_any_element();
        (element.request_layout(window, cx), element)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        element: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        element.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        element: &mut AnyElement,
        _prepaint: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        element.paint(window, cx);
    }
}

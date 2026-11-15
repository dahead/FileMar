//! Looping indicators (work of unknown length: spinners, the busy bar) through filemar's frame limiter, instead of
//! GPUI's repeating animation, which asks for every frame at full rate: at 20 frames per second without a graphics
//! card ("Reduce motion: Automatic"), standing still with "Reduce motion: On". The phase comes from the shared
//! animation clock ([`super::now`]), so an indicator keeps its speed at any frame rate and needs no state.

use super::Ask;
use crate::shared::Shared;
use filemar_core::settings::{ReduceMotion, Settings};
use gpui::{AnyElement, App, Bounds, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels};
use gpui::{Element, Window};
use std::sync::atomic::{AtomicU32, Ordering};

/// The phase an indicator stands still at with "Reduce motion: On" (the busy bar's segment in the middle).
const STILL: f32 = 0.5;

/// Frames looping indicators asked for at once and delayed (low frame rate), for the self-test.
static AT_ONCE: AtomicU32 = AtomicU32::new(0);
static DELAYED: AtomicU32 = AtomicU32::new(0);

/// Frames looping indicators have asked for since the start: (at the full rate, at the low frame rate).
pub fn frames_asked() -> (u32, u32) {
    (AT_ONCE.load(Ordering::Relaxed), DELAYED.load(Ordering::Relaxed))
}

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
                match super::request_frame(window, cx) {
                    Ask::AtOnce => AT_ONCE.fetch_add(1, Ordering::Relaxed),
                    Ask::Delayed => DELAYED.fetch_add(1, Ordering::Relaxed),
                    Ask::Pending => 0,
                };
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

#[cfg(test)]
mod tests {
    use super::phase;
    use filemar_core::settings::{ReduceMotion, Settings};

    fn settings(reduce_motion: ReduceMotion) -> Settings {
        Settings { reduce_motion, ..Settings::default() }
    }

    #[test]
    fn the_phase_follows_the_clock() {
        let s = settings(ReduceMotion::Automatic);
        assert_eq!(phase(0.0, 1.0, &s), Some(0.0));
        assert!((phase(2.25, 1.0, &s).unwrap() - 0.25).abs() < 1e-6);
        assert!((phase(1.35, 0.9, &s).unwrap() - 0.5).abs() < 1e-5);
        assert_eq!(phase(2.5, 1.25, &settings(ReduceMotion::Off)), Some(0.0));
    }

    #[test]
    fn reduce_motion_on_stands_still() {
        assert_eq!(phase(0.4, 1.0, &settings(ReduceMotion::On)), None);
    }
}

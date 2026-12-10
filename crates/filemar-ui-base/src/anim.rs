//! Time-based, interruptible animation of one value (`filemar-ui` §4): a new target starts from the current value,
//! so retargeting never jumps. Ease-out (decelerating), duration from `theme::metrics`; a zero duration (reduced
//! motion) jumps to the target at once. Times are seconds since the process start ([`now`]).

use crate::theme::metrics;
use filemar_core::settings::{ReduceMotion, Settings};
use gpui::{
    AnyElement, App, Bounds, Element, ElementId, EntityId, GlobalElementId, InspectorElementId, IntoElement, LayoutId,
    Pixels, Window, WindowId,
};
use std::cell::RefCell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Seconds since the first call (the animation clock of every window).
pub fn now() -> f64 {
    // Set by the first call; process-wide so every window shares one animation clock.
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

/// How much motion the user wants: the setting "Reduce motion" as the animations read it. Whether rendering runs
/// without a graphics card is asked when it is read, as only the first window finds that out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Motion(ReduceMotion);

impl Motion {
    /// The motion the settings ask for.
    pub fn of(settings: &Settings) -> Motion {
        Motion(settings.appearance.reduce_motion)
    }

    /// The duration of a functional animation in seconds of the animation clock ([`now`]), or zero with "Reduce
    /// motion: On".
    pub fn duration(self, base: Duration) -> f32 {
        if self.0 == ReduceMotion::On { 0.0 } else { base.as_secs_f32() }
    }

    /// "Reduce motion: Automatic" without a graphics card: functional animations run at 20 frames per second.
    pub fn low_frame_rate(self) -> bool {
        self.0 == ReduceMotion::Automatic && software_rendering()
    }

    /// Whether decorative transitions (quick look growing, the operations panel fading) are skipped: with "Reduce
    /// motion: On", and with "Automatic" without a graphics card.
    pub fn transitions_off(self) -> bool {
        self.0 == ReduceMotion::On || self.low_frame_rate()
    }
}

/// [`Motion::duration`] of the motion the settings ask for.
pub fn duration(base: Duration, settings: &Settings) -> f32 {
    Motion::of(settings).duration(base)
}

/// Whether the windows render on a software adapter (WARP, llvmpipe): read once from the first window's GPU.
static SOFTWARE: AtomicBool = AtomicBool::new(false);
// Set with `SOFTWARE` by the first window's probe; process-wide because the GPU is the same for every window.
static PROBED: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// Views (in their windows) with a delayed frame pending (low frame rate), so a frame asks for at most one.
    static PENDING: RefCell<Vec<(WindowId, EntityId)>> = const { RefCell::new(Vec::new()) };
}

/// Reads the adapter of `window` once per process (every window shares GPUI's one GPU context).
pub fn probe_renderer(window: &Window) {
    if !PROBED.swap(true, Ordering::Relaxed)
        && let Some(specs) = window.gpu_specs()
    {
        SOFTWARE.store(specs.is_software_emulated, Ordering::Relaxed);
    }
}

/// Whether rendering runs without a graphics card.
pub fn software_rendering() -> bool {
    SOFTWARE.load(Ordering::Relaxed)
}

/// [`Motion::transitions_off`] of the motion the settings ask for.
pub fn transitions_off(settings: &Settings) -> bool {
    Motion::of(settings).transitions_off()
}

/// How [`request_frame`] asked for the next frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask {
    /// At the full frame rate.
    AtOnce,
    /// After [`metrics::LOW_FRAME_RATE_INTERVAL`] (low frame rate).
    Delayed,
    /// A delayed frame of this view was already pending.
    Pending,
}

/// Asks for the next frame of an animation (call while painting): at once, or after
/// [`metrics::LOW_FRAME_RATE_INTERVAL`] at the low frame rate. Animations are time based, so they keep their
/// duration and only show fewer steps. Like GPUI's own request, the next frame renders the view being painted
/// again (not every view of the window).
pub fn request_frame(window: &mut Window, cx: &mut App) -> Ask {
    if !crate::theme::settings(cx).is_some_and(|s| Motion::of(s).low_frame_rate()) {
        window.request_animation_frame();
        return Ask::AtOnce;
    }
    let key = (window.window_handle().window_id(), window.current_view());
    let first = PENDING.with_borrow_mut(|p| {
        !p.contains(&key) && {
            p.push(key);
            true
        }
    });
    if !first {
        return Ask::Pending;
    }
    window
        .spawn(cx, async move |cx| {
            cx.background_executor().timer(metrics::LOW_FRAME_RATE_INTERVAL).await;
            PENDING.with_borrow_mut(|p| p.retain(|k| *k != key));
            let _ = cx.update(|_, cx| cx.notify(key.1));
        })
        .detach();
    Ask::Delayed
}

#[derive(Clone, Copy, Debug)]
pub struct Anim {
    from: f32,
    to: f32,
    /// [`now`] when the current move started.
    start: f64,
}

impl Default for Anim {
    /// At rest at 0 (closed).
    fn default() -> Self {
        Self::new(0.0)
    }
}

impl Anim {
    pub fn new(value: f32) -> Self {
        Self { from: value, to: value, start: 0.0 }
    }

    /// The value at time `now`.
    pub fn get(&self, now: f64, duration: f32) -> f32 {
        let t = self.progress(now, duration);
        if t >= 1.0 {
            return self.to;
        }
        let eased = 1.0 - (1.0 - t).powi(3);
        self.from + (self.to - self.from) * eased
    }

    /// The value it is moving to.
    pub fn target(&self) -> f32 {
        self.to
    }

    /// Moves towards `to`, starting from where the value is now.
    pub fn set(&mut self, to: f32, now: f64, duration: f32) {
        if (to - self.to).abs() < 0.01 {
            return;
        }
        self.from = self.get(now, duration);
        self.to = to;
        self.start = now;
        if duration <= 0.0 {
            self.from = to;
        }
    }

    /// Jumps to `value`.
    pub fn snap(&mut self, value: f32) {
        *self = Self::new(value);
    }

    pub fn is_moving(&self, now: f64, duration: f32) -> bool {
        self.from != self.to && self.progress(now, duration) < 1.0
    }

    fn progress(&self, now: f64, duration: f32) -> f32 {
        if duration <= 0.0 {
            return 1.0;
        }
        (((now - self.start) as f32) / duration).clamp(0.0, 1.0)
    }
}

// Looping indicators (work of unknown length: spinners, the busy bar) through filemar's frame limiter, instead of
// GPUI's repeating animation, which asks for every frame at full rate: at 20 frames per second without a graphics
// card ("Reduce motion: Automatic"), standing still with "Reduce motion: On". The phase comes from the shared
// animation clock ([`now`]), so an indicator keeps its speed at any frame rate and needs no state.
/// The phase an indicator stands still at with "Reduce motion: On" (the busy bar's segment in the middle).
const STILL: f32 = 0.5;

/// The phase (0…1) of an indicator that repeats every `period`, at time `now`; `None` when it stands still
/// ("Reduce motion: On").
pub fn phase(now: f64, period: Duration, settings: &Settings) -> Option<f32> {
    if settings.appearance.reduce_motion == ReduceMotion::On || period.is_zero() {
        return None;
    }
    Some((now / period.as_secs_f64()).fract() as f32)
}

/// `element` shaped by `animator` with the phase (0…1) of a loop of `period`; asks for frames only while it is
/// painted.
pub fn looping<E: IntoElement + 'static>(
    element: E,
    period: Duration,
    animator: impl FnOnce(E, f32) -> E + 'static,
) -> Looping<E> {
    Looping { element: Some(element), period, animator: Some(Box::new(animator)) }
}

pub struct Looping<E> {
    element: Option<E>,
    period: Duration,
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
        let t = match crate::theme::settings(cx).and_then(|s| phase(now(), self.period, s)) {
            Some(t) => {
                request_frame(window, cx);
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

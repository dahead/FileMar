//! Frame times for the self-test: while it runs, every window's root element is wrapped in a [`FrameTimer`] that
//! measures the window's whole frame on the UI thread – building the elements (`Root::render`, started by
//! [`begin`]), layout, prepaint and paint – and hands the result with the active list's state as of that frame to
//! the self-test's driver (a channel it awaits). Without the self-test nothing is wrapped.

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels,
    Window, WindowId,
};
use std::cell::RefCell;
use std::time::Instant;

thread_local! {
    /// Where painted frames go (set while the self-test runs).
    static SINK: RefCell<Option<UnboundedSender<Frame>>> = const { RefCell::new(None) };
}

/// One painted frame of a window.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub window: WindowId,
    /// Render + layout + prepaint + paint, in ms.
    pub work_ms: f64,
    /// When the paint ended.
    pub painted: Instant,
    /// Shown items of the active list and whether it was loading, as this frame drew it.
    pub list: Option<(usize, bool)>,
    /// No frame was painted in time: a stand-in with the list's state read directly and no frame time.
    pub stand_in: bool,
}

/// Starts collecting frames; the driver reads them from the returned channel.
pub fn install() -> UnboundedReceiver<Frame> {
    let (tx, rx) = unbounded();
    SINK.with(|s| *s.borrow_mut() = Some(tx));
    rx
}

/// Called first thing in `Root::render`: the start of the frame while the self-test runs.
pub fn begin() -> Option<Instant> {
    SINK.with(|s| s.borrow().is_some()).then(Instant::now)
}

/// Wraps the window's root element when the frame is measured (`started` from [`begin`]); `list` is asked only
/// then.
pub fn timed(
    started: Option<Instant>,
    child: impl IntoElement,
    window: &Window,
    list: impl FnOnce() -> Option<(usize, bool)>,
) -> AnyElement {
    match started {
        None => child.into_any_element(),
        Some(started) => FrameTimer {
            child: child.into_any_element(),
            started,
            window: window.window_handle().window_id(),
            list: list(),
        }
        .into_any_element(),
    }
}

struct FrameTimer {
    child: AnyElement,
    started: Instant,
    window: WindowId,
    list: Option<(usize, bool)>,
}

impl IntoElement for FrameTimer {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for FrameTimer {
    type RequestLayoutState = ();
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
    ) -> (LayoutId, ()) {
        // The child's layout id: the timer adds no box of its own.
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _layout: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _layout: &mut (),
        _prepaint: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
        let painted = Instant::now();
        let frame = Frame {
            window: self.window,
            work_ms: (painted - self.started).as_secs_f64() * 1000.0,
            painted,
            list: self.list,
            stand_in: false,
        };
        SINK.with(|s| {
            if let Some(tx) = s.borrow().as_ref() {
                let _ = tx.unbounded_send(frame);
            }
        });
    }
}

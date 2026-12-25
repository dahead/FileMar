//! The overlay scroll bar ([`Scrollbar`]): a thin thumb at the edge of the view of a `ScrollHandle`, shown only
//! when the content is longer than the view, wider under the pointer, draggable (the drag goes on outside the bar
//! until the button is released); a press beside the thumb moves it there. The bar reads the handle's view and
//! offsets of the frame being drawn, so it lies over the content and may sit anywhere inside the view's parent.
//! An application can draw the bar itself ([`BarDrawing`]), with an arrow at each end that scrolls while it is held.

use std::time::{Duration, Instant};

use gpui::{
    Along as _, App, Axis, Bounds, ElementId, Entity, Hitbox, HitboxBehavior, Hsla, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, RenderOnce,
    ScrollHandle, Styled as _, Window, canvas, fill, hsla, px, size,
};

/// How a scroll bar's thumb is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thumb {
    pub color: Hsla,
    /// Its thickness across the bar.
    pub width: f32,
    /// Its corners; at most half its width shows, which makes round ends.
    pub radius: f32,
}

/// How a scroll bar is drawn.
#[derive(Clone, Copy, Debug)]
pub enum ScrollbarStyle {
    /// A thumb over the content.
    Overlay {
        /// While the pointer is elsewhere.
        rest: Thumb,
        /// Under the pointer and while it is dragged.
        active: Thumb,
    },
    /// All of it by the application.
    Drawn(BarDrawing),
}

/// An end of a scroll bar, and the arrow there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarEnd {
    /// The upper or left one.
    Start,
    /// The lower or right one.
    End,
}

/// Where the parts of a scroll bar lie, in window coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarParts {
    pub axis: Axis,
    pub start_arrow: Bounds<Pixels>,
    pub end_arrow: Bounds<Pixels>,
    /// Between the arrows.
    pub track: Bounds<Pixels>,
    pub thumb: Bounds<Pixels>,
    /// The arrow held down.
    pub held: Option<BarEnd>,
}

/// A scroll bar the application draws: its sizes and what paints it.
#[derive(Clone, Copy, Debug)]
pub struct BarDrawing {
    thickness: f32,
    arrow: f32,
    paint: fn(&BarParts, &mut Window, &mut App),
}

impl BarDrawing {
    /// A bar `thickness` across, with an arrow of the length `arrow` at each end, painted by `paint`.
    pub fn new(thickness: f32, arrow: f32, paint: fn(&BarParts, &mut Window, &mut App)) -> Self {
        Self {
            thickness,
            arrow,
            paint,
        }
    }
}

impl ScrollbarStyle {
    /// A thin thumb with round ends in these colors, wider while it is active.
    pub fn round(rest: Hsla, active: Hsla) -> Self {
        let thumb = |color, width: f32| Thumb {
            color,
            width,
            radius: width / 2.0,
        };
        ScrollbarStyle::Overlay {
            rest: thumb(rest, 4.0),
            active: thumb(active, 7.0),
        }
    }

    fn frame(&self) -> BarFrame {
        match self {
            ScrollbarStyle::Overlay { .. } => BarFrame {
                thickness: Bar::THICKNESS,
                arrow: 0.0,
            },
            ScrollbarStyle::Drawn(drawing) => BarFrame {
                thickness: drawing.thickness,
                arrow: drawing.arrow,
            },
        }
    }

    fn paint(
        &self,
        bar: &Bar,
        grab: Option<Grab>,
        hovered: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        match self {
            ScrollbarStyle::Overlay { rest, active } => {
                let thumb = if grab.is_some() || hovered {
                    active
                } else {
                    rest
                };
                window.paint_quad(
                    fill(bar.thumb_bounds(thumb.width), thumb.color)
                        .corner_radii(px(thumb.radius.min(thumb.width / 2.0))),
                );
            }
            ScrollbarStyle::Drawn(drawing) => (drawing.paint)(&bar.parts(grab), window, cx),
        }
    }
}

/// The sizes of a bar that do not depend on what it scrolls.
#[derive(Clone, Copy)]
struct BarFrame {
    thickness: f32,
    /// The length of the arrow at each end, 0 for none.
    arrow: f32,
}

impl Default for ScrollbarStyle {
    fn default() -> Self {
        Self::round(hsla(0., 0., 0.55, 0.6), hsla(0., 0., 0.7, 0.85))
    }
}

/// The overlay scroll bar along `axis` of the element tracked by a `ScrollHandle`.
#[derive(IntoElement)]
pub struct Scrollbar {
    id: ElementId,
    handle: ScrollHandle,
    axis: Axis,
    style: ScrollbarStyle,
    /// The bar along the other axis may show too: this one stops short of the corner where they meet.
    shares_corner: bool,
}

impl Scrollbar {
    /// The bar along `axis` of the element `handle` tracks. `id` keeps a drag going from frame to frame; it has to
    /// be unique among the ids drawn beside it.
    pub fn new(
        id: impl Into<ElementId>,
        handle: &ScrollHandle,
        axis: Axis,
        style: ScrollbarStyle,
    ) -> Self {
        Self {
            id: id.into(),
            handle: handle.clone(),
            axis,
            style,
            shares_corner: false,
        }
    }

    /// Stops short of the corner a bar along the other axis may show in.
    pub(crate) fn sharing_corner(mut self, shares_corner: bool) -> Self {
        self.shares_corner = shares_corner;
        self
    }
}

impl RenderOnce for Scrollbar {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let Scrollbar {
            id,
            handle,
            axis,
            style,
            shares_corner,
        } = self;
        canvas(
            move |_, window, cx| {
                let bar = Bar::of(&handle, axis, shares_corner, style.frame())?;
                let grab = window.use_keyed_state(id, cx, |_, _| None::<Grab>);
                let hitbox =
                    window.insert_hitbox(bar.bounds, HitboxBehavior::BlockMouseExceptScroll);
                Some((bar, handle, hitbox, grab, style))
            },
            move |_, drawn, window, cx| {
                let Some((bar, handle, hitbox, grab, style)) = drawn else {
                    return;
                };
                let hovered = hitbox.is_hovered(window);
                let held = *grab.read(cx);
                style.paint(&bar, held, hovered, window, cx);
                if let Some(Grab::Arrow { end, since }) = held {
                    if since.elapsed() >= ARROW_DELAY {
                        bar.step(&handle, end, ARROW_GLIDE);
                    }
                    window.request_animation_frame();
                }
                listen(bar, handle, hitbox, grab, hovered, window);
            },
        )
        .absolute()
        .size_0()
    }
}

/// How far a press on an arrow scrolls.
const ARROW_STEP: f32 = 28.0;
/// How long an arrow is held before it goes on scrolling, and how far it then scrolls in each frame.
const ARROW_DELAY: Duration = Duration::from_millis(300);
const ARROW_GLIDE: f32 = 8.0;

/// What the pointer holds of the bar.
#[derive(Clone, Copy)]
enum Grab {
    /// The thumb, this far from its start.
    Thumb(f32),
    /// The arrow at `end`.
    Arrow { end: BarEnd, since: Instant },
}

/// A bar's geometry for the view and offsets of a scroll handle.
#[derive(Clone, Copy)]
struct Bar {
    axis: Axis,
    /// The strip at the view's edge the bar takes, in window coordinates (where the pointer hits it).
    bounds: Bounds<Pixels>,
    /// What the thumb runs in: the bar without its arrows.
    track: Bounds<Pixels>,
    /// The track's length.
    length: f32,
    /// How far the content scrolls along the axis.
    max: f32,
    /// The thumb's length.
    thumb: f32,
    /// The thumb's start, from the track's start.
    start: f32,
}

impl Bar {
    /// Thickness of an overlay bar (pointer target); the thumb drawn in it is thinner.
    const THICKNESS: f32 = 12.0;
    /// Room between the thumb and the view's edge.
    const EDGE_GAP: f32 = 2.0;
    /// The shortest thumb, unless the track itself is shorter.
    const THUMB_MIN: f32 = 24.0;
    /// Content that overflows by less needs no bar (rounding).
    const MIN_OVERFLOW: f32 = 0.5;

    /// `None` when everything fits along `axis`.
    fn of(handle: &ScrollHandle, axis: Axis, shares_corner: bool, frame: BarFrame) -> Option<Bar> {
        let view = handle.bounds();
        let viewport = f32::from(view.size.along(axis));
        let max = f32::from(handle.max_offset().along(axis));
        let whole = viewport - if shares_corner { frame.thickness } else { 0.0 };
        // A bar too short for its arrows and a thumb goes without the arrows.
        let arrow = if whole >= 2.0 * frame.arrow + Self::THUMB_MIN {
            frame.arrow
        } else {
            0.0
        };
        let length = whole - 2.0 * arrow;
        if length <= 0.0 || max <= Self::MIN_OVERFLOW {
            return None;
        }
        let thumb =
            (length * viewport / (viewport + max)).clamp(Self::THUMB_MIN.min(length), length);
        let offset = (-f32::from(handle.offset().along(axis))).clamp(0.0, max);
        let cross = axis.invert();
        let strip = |from: f32, length: f32| {
            Bounds::new(
                view.origin
                    .apply_along(axis, |start| start + px(from))
                    .apply_along(cross, |start| {
                        start + view.size.along(cross) - px(frame.thickness)
                    }),
                size(px(0.), px(0.))
                    .apply_along(axis, |_| px(length))
                    .apply_along(cross, |_| px(frame.thickness)),
            )
        };
        let track = strip(arrow, length);
        Some(Bar {
            axis,
            bounds: strip(0.0, whole),
            track,
            length,
            max,
            thumb,
            start: (length - thumb) * offset / max,
        })
    }

    /// How far `position` lies along the track from its start.
    fn along(&self, position: Point<Pixels>) -> f32 {
        f32::from(position.along(self.axis) - self.track.origin.along(self.axis))
    }

    /// The arrow at `position`.
    fn arrow_at(&self, position: Point<Pixels>) -> Option<BarEnd> {
        match self.along(position) {
            at if at < 0.0 => Some(BarEnd::Start),
            at if at > self.length => Some(BarEnd::End),
            _ => None,
        }
    }

    /// Scrolls by `distance` towards `end`.
    fn step(&self, handle: &ScrollHandle, end: BarEnd, distance: f32) {
        let by = match end {
            BarEnd::Start => distance,
            BarEnd::End => -distance,
        };
        let moved = |at: Pixels| px((f32::from(at) + by).clamp(-self.max, 0.0));
        handle.set_offset(handle.offset().apply_along(self.axis, moved));
    }

    /// Where its parts lie.
    fn parts(&self, grab: Option<Grab>) -> BarParts {
        let axis = self.axis;
        let arrow = self.track.origin.along(axis) - self.bounds.origin.along(axis);
        let part = |from: Pixels, length: Pixels| {
            Bounds::new(
                self.bounds.origin.apply_along(axis, |_| from),
                self.bounds.size.apply_along(axis, |_| length),
            )
        };
        let start = self.track.origin.along(axis);
        BarParts {
            axis,
            start_arrow: part(self.bounds.origin.along(axis), arrow),
            end_arrow: part(start + px(self.length), arrow),
            track: self.track,
            thumb: part(start + px(self.start), px(self.thumb)),
            held: grab.and_then(|grab| match grab {
                Grab::Thumb(_) => None,
                Grab::Arrow { end, .. } => Some(end),
            }),
        }
    }

    fn on_thumb(&self, at: f32) -> bool {
        (self.start..=self.start + self.thumb).contains(&at)
    }

    /// Scrolls so the thumb's start lands at `start`.
    fn scroll_to(&self, handle: &ScrollHandle, start: f32) {
        let room = (self.length - self.thumb).max(1.0);
        let offset = (start / room).clamp(0.0, 1.0) * self.max;
        handle.set_offset(handle.offset().apply_along(self.axis, |_| px(-offset)));
    }

    /// Where a thumb `width` thick is drawn: at the view's edge, thinner than the track.
    fn thumb_bounds(&self, width: f32) -> Bounds<Pixels> {
        let cross = self.axis.invert();
        let edge = self.track.origin.along(cross) + self.track.size.along(cross);
        Bounds::new(
            self.track
                .origin
                .apply_along(self.axis, |start| start + px(self.start))
                .apply_along(cross, |_| edge - px(Self::EDGE_GAP + width)),
            size(px(0.), px(0.))
                .apply_along(self.axis, |_| px(self.thumb))
                .apply_along(cross, |_| px(width)),
        )
    }
}

/// The bar's mouse listeners of this frame: a press on the bar, the hover change (repaint), and while a drag runs
/// every move and the release anywhere in the window.
fn listen(
    bar: Bar,
    handle: ScrollHandle,
    hitbox: Hitbox,
    grab: Entity<Option<Grab>>,
    hovered: bool,
    window: &mut Window,
) {
    let (pressed, on_bar, grabbed) = (handle.clone(), hitbox.clone(), grab.clone());
    window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
        if !phase.bubble() || e.button != MouseButton::Left || !on_bar.is_hovered(window) {
            return;
        }
        cx.stop_propagation();
        window.refresh();
        if let Some(end) = bar.arrow_at(e.position) {
            bar.step(&pressed, end, ARROW_STEP);
            let since = Instant::now();
            grabbed.update(cx, |grab, _| *grab = Some(Grab::Arrow { end, since }));
            return;
        }
        let at = bar.along(e.position);
        let held = if bar.on_thumb(at) {
            at - bar.start
        } else {
            bar.thumb / 2.0
        };
        bar.scroll_to(&pressed, at - held);
        grabbed.update(cx, |grab, _| *grab = Some(Grab::Thumb(held)));
    });
    window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, _| {
        if phase.bubble() && hitbox.is_hovered(window) != hovered {
            window.refresh();
        }
    });
    let moved = grab.clone();
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
        if !phase.capture() {
            return;
        }
        match *moved.read(cx) {
            Some(Grab::Thumb(held)) if e.pressed_button == Some(MouseButton::Left) => {
                bar.scroll_to(&handle, bar.along(e.position) - held);
            }
            Some(Grab::Arrow { .. }) if e.pressed_button == Some(MouseButton::Left) => {}
            Some(_) => moved.update(cx, |grab, _| *grab = None),
            // No drag runs.
            None => return,
        }
        window.refresh();
    });
    window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
        if phase.capture() && grab.read(cx).is_some() {
            grab.update(cx, |grab, _| *grab = None);
            window.refresh();
        }
    });
}

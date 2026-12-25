//! The overlay scroll bar ([`Scrollbar`]): a thin thumb at the edge of the view of a `ScrollHandle`, shown only
//! when the content is longer than the view, wider under the pointer, draggable (the drag goes on outside the bar
//! until the button is released); a press beside the thumb moves it there. The bar reads the handle's view and
//! offsets of the frame being drawn, so it lies over the content and may sit anywhere inside the view's parent.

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

/// The thumb of a scroll bar in its two states.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollbarStyle {
    /// While the pointer is elsewhere.
    pub rest: Thumb,
    /// Under the pointer and while it is dragged.
    pub active: Thumb,
}

impl ScrollbarStyle {
    /// A thin thumb with round ends in these colors, wider while it is active.
    pub fn round(rest: Hsla, active: Hsla) -> Self {
        let thumb = |color, width: f32| Thumb {
            color,
            width,
            radius: width / 2.0,
        };
        Self {
            rest: thumb(rest, 4.0),
            active: thumb(active, 7.0),
        }
    }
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
                let bar = Bar::of(&handle, axis, shares_corner)?;
                let grab = window.use_keyed_state(id, cx, |_, _| None::<Grab>);
                let hitbox =
                    window.insert_hitbox(bar.track, HitboxBehavior::BlockMouseExceptScroll);
                Some((bar, handle, hitbox, grab))
            },
            move |_, drawn, window, cx| {
                let Some((bar, handle, hitbox, grab)) = drawn else {
                    return;
                };
                let hovered = hitbox.is_hovered(window);
                let thumb = if grab.read(cx).is_some() || hovered {
                    style.active
                } else {
                    style.rest
                };
                window.paint_quad(
                    fill(bar.thumb_bounds(thumb.width), thumb.color)
                        .corner_radii(px(thumb.radius.min(thumb.width / 2.0))),
                );
                listen(bar, handle, hitbox, grab, hovered, window);
            },
        )
        .absolute()
        .size_0()
    }
}

/// Where the thumb was grabbed, from its start, while a drag runs.
#[derive(Clone, Copy)]
struct Grab(f32);

/// A bar's geometry for the view and offsets of a scroll handle.
#[derive(Clone, Copy)]
struct Bar {
    axis: Axis,
    /// The strip at the view's edge the bar takes, in window coordinates (where the pointer hits it).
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
    /// Thickness of the track (pointer target); the thumb drawn in it is thinner.
    const THICKNESS: f32 = 12.0;
    /// Room between the thumb and the view's edge.
    const EDGE_GAP: f32 = 2.0;
    /// The shortest thumb, unless the track itself is shorter.
    const THUMB_MIN: f32 = 24.0;
    /// Content that overflows by less needs no bar (rounding).
    const MIN_OVERFLOW: f32 = 0.5;

    /// `None` when everything fits along `axis`.
    fn of(handle: &ScrollHandle, axis: Axis, shares_corner: bool) -> Option<Bar> {
        let view = handle.bounds();
        let viewport = f32::from(view.size.along(axis));
        let max = f32::from(handle.max_offset().along(axis));
        let length = viewport - if shares_corner { Self::THICKNESS } else { 0.0 };
        if length <= 0.0 || max <= Self::MIN_OVERFLOW {
            return None;
        }
        let thumb =
            (length * viewport / (viewport + max)).clamp(Self::THUMB_MIN.min(length), length);
        let offset = (-f32::from(handle.offset().along(axis))).clamp(0.0, max);
        let cross = axis.invert();
        let track = Bounds::new(
            view.origin.apply_along(cross, |start| {
                start + view.size.along(cross) - px(Self::THICKNESS)
            }),
            size(px(0.), px(0.))
                .apply_along(axis, |_| px(length))
                .apply_along(cross, |_| px(Self::THICKNESS)),
        );
        Some(Bar {
            axis,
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
        let at = bar.along(e.position);
        let held = if bar.on_thumb(at) {
            at - bar.start
        } else {
            bar.thumb / 2.0
        };
        bar.scroll_to(&pressed, at - held);
        grabbed.update(cx, |grab, _| *grab = Some(Grab(held)));
        cx.stop_propagation();
        window.refresh();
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
            Some(Grab(held)) if e.pressed_button == Some(MouseButton::Left) => {
                bar.scroll_to(&handle, bar.along(e.position) - held);
            }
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

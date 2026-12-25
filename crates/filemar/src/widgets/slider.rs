//! A horizontal slider (Fluent): track with the filled part in the accent color, a round thumb and the value with
//! its unit on the right. It edits one of several values in a row ([`Stop`]): those of a [`Bounded`] type, which brings
//! its range, step and unit, or any others. Drag or click to change it, arrow keys step it while it has the focus. Emits [`SliderEvent::Changed`] while dragging and
//! [`SliderEvent::Committed`] when the value is final (release, click, key), so expensive work (saving the settings)
//! waits for the end.

use super::bounded::Bounded;
use filemar_core::keys::Key;
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::text::Painter;
use filemar_ui_base::theme::look::{Bevel, Dress as _, KnobShape, Part, State, Surface};
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    App, Bounds, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point, Render, SharedString, Styled as _, Window, canvas,
    div, prelude::FluentBuilder as _, px,
};
use gpui_focus::reveal_on_arrival;
use std::cell::Cell;
use std::rc::Rc;

pub(crate) enum SliderEvent<T> {
    /// While dragging (the value is read when it is committed).
    Changed,
    Committed(T),
}

/// A value the slider stops at.
#[derive(Clone)]
pub(crate) struct Stop<T> {
    pub(crate) value: T,
    /// The value as the user reads it, with its unit.
    pub(crate) text: SharedString,
}

/// The values a slider stops at, in their order, and the one it is at.
#[derive(Clone)]
pub(crate) struct Stops<T> {
    first: Stop<T>,
    others: Vec<Stop<T>>,
    at: usize,
}

impl<T: Clone> Stops<T> {
    /// `None` without any; `at` behind the last one is the last one.
    pub(crate) fn new(stops: Vec<Stop<T>>, at: usize) -> Option<Stops<T>> {
        let mut stops = stops.into_iter();
        let (first, others) = (stops.next()?, stops.collect::<Vec<_>>());
        let at = at.min(others.len());
        Some(Stops { first, others, at })
    }

    fn last(&self) -> usize {
        self.others.len()
    }

    fn current(&self) -> &Stop<T> {
        self.at.checked_sub(1).and_then(|other| self.others.get(other)).unwrap_or(&self.first)
    }

    /// Where the current one lies, 0 at the first to 1 at the last.
    fn fraction(&self) -> f32 {
        self.at as f32 / self.last().max(1) as f32
    }

    /// The one at `fraction` of the way.
    fn at_fraction(&self, fraction: f32) -> usize {
        (fraction.clamp(0.0, 1.0) * self.last() as f32).round() as usize
    }

    /// The one `steps` further on (negative: back), at most the last or first.
    fn stepped(&self, steps: isize) -> usize {
        self.at.saturating_add_signed(steps).min(self.last())
    }
}

impl<T: Bounded> Stops<T> {
    /// All values of the type, at `value`.
    fn of(value: T) -> Stops<T> {
        let stop = |value: T| Stop { value, text: value.text().into() };
        let index = |value: T| (value.number() - T::MIN) / T::STEP.max(1);
        let others = (1..=index(T::snapped(T::MAX))).map(|i| stop(T::from_number(T::MIN + i * T::STEP.max(1))));
        let at = usize::try_from(index(T::snapped(value.number()))).unwrap_or(0);
        Stops { first: stop(T::from_number(T::MIN)), others: others.collect(), at }
    }
}

pub(crate) struct Slider<T> {
    stops: Stops<T>,
    width: f32,
    dragging: bool,
    focus: FocusHandle,
    /// Bounds of the track in the last frame (pointer → value).
    track: Rc<Cell<Bounds<Pixels>>>,
}

impl<T: 'static> EventEmitter<SliderEvent<T>> for Slider<T> {}

impl<T: 'static> Focusable for Slider<T> {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl<T: Bounded> Slider<T> {
    /// One for all values of the type.
    pub(crate) fn new(value: T, cx: &mut Context<Self>) -> Self {
        Slider::between(Stops::of(value), cx)
    }

    /// Follows a value changed elsewhere (no event).
    pub(crate) fn set_value(&mut self, value: T, cx: &mut Context<Self>) {
        if self.stops.current().value != value {
            self.follow(Stops::of(value), cx);
        }
    }
}

impl<T: Clone + 'static> Slider<T> {
    pub(crate) fn between(stops: Stops<T>, cx: &mut Context<Self>) -> Self {
        Slider {
            stops,
            width: m::SETTINGS_CHOICE_WIDTH - 70.0,
            dragging: false,
            focus: cx.focus_handle().tab_stop(true),
            track: Rc::new(Cell::new(Bounds::default())),
        }
    }

    /// Follows values changed elsewhere (no event).
    pub(crate) fn follow(&mut self, stops: Stops<T>, cx: &mut Context<Self>) {
        if !self.dragging {
            let is_moved = (self.stops.at, &self.stops.current().text) != (stops.at, &stops.current().text);
            self.stops = stops;
            if is_moved {
                cx.notify();
            }
        }
    }

    fn stop_at(&self, x: Pixels) -> usize {
        let b = self.track.get();
        let w = f32::from(b.size.width).max(1.0);
        self.stops.at_fraction(f32::from(x - b.origin.x) / w)
    }

    fn set(&mut self, at: usize, commit: bool, cx: &mut Context<Self>) {
        let changed = at != self.stops.at;
        self.stops.at = at;
        if changed {
            cx.emit(SliderEvent::Changed);
        }
        if commit {
            cx.emit(SliderEvent::Committed(self.stops.current().value.clone()));
        }
        cx.notify();
    }

    fn mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.dragging = true;
        let at = self.stop_at(e.position.x);
        self.set(at, false, cx);
    }

    /// The pointer during a drag, anywhere in the window ([`super::drag::tracker`]).
    fn drag_to(&mut self, position: Point<Pixels>, _: &mut Window, cx: &mut Context<Self>) {
        if self.dragging {
            let at = self.stop_at(position.x);
            self.set(at, false, cx);
        }
    }

    fn drag_end(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.dragging) {
            cx.emit(SliderEvent::Committed(self.stops.current().value.clone()));
            cx.notify();
        }
    }

    fn key_down(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let at = match Key::of(&e.keystroke) {
            Some(Key::ArrowLeft | Key::ArrowDown) => self.stops.stepped(-1),
            Some(Key::ArrowRight | Key::ArrowUp) => self.stops.stepped(1),
            Some(Key::Home) => 0,
            Some(Key::End) => self.stops.last(),
            Some(Key::PageUp) => self.stops.stepped(4),
            Some(Key::PageDown) => self.stops.stepped(-4),
            _ => return,
        };
        cx.stop_propagation();
        self.set(at, true, cx);
    }

    fn paint_track(&self, p: &Palette) -> impl IntoElement {
        let t = self.stops.fraction();
        let track = self.track.clone();
        /// Height of the row the knob runs in.
        const ROW: f32 = 20.0;
        let knob = p.surface(Part::Knob, State::Rest);
        let form = p.look.sizes().slider;
        let groove_top = (ROW - form.groove) / 2.0;
        div()
            .relative()
            .flex_none()
            .w(px(self.width))
            .h(px(ROW))
            .child(canvas(move |bounds, _, _| track.set(bounds), |_, _, _, _| {}).absolute().size_full())
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(groove_top))
                    .w_full()
                    .h(px(form.groove))
                    .rounded(px(form.groove / 2.0))
                    .dress(&p.surface(Part::Groove, State::Rest)),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(groove_top))
                    .w(px(self.width * t))
                    .h(px(form.groove))
                    .rounded(px(form.groove / 2.0))
                    .dress(&p.surface(Part::GrooveFilled, State::Rest)),
            )
            .child(
                div()
                    .absolute()
                    .top(px((ROW - form.knob.y) / 2.0))
                    .left(px(self.width * t - form.knob.x / 2.0))
                    .w(px(form.knob.x))
                    .h(px(form.knob.y))
                    .map(|d| match form.shape {
                        KnobShape::Plate => d
                            .rounded(px(form.knob.y / 2.0))
                            .border_1()
                            .dress(&knob)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .size(px(if self.dragging { 10.0 } else { 12.0 }))
                                    .rounded(px(6.0))
                                    .bg(knob.mark_or(p.accent)),
                            ),
                        KnobShape::Pointer => d.child(pointer(knob)),
                    }),
            )
    }
}

/// A knob that points down at its place, in `skin`, with a grip of its light and shade.
fn pointer(skin: Surface) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            /// The lines of the grip, how long they are, and how far apart.
            const LINES: u8 = 3;
            const LENGTH: f32 = 7.0;
            const STEP: f32 = 3.0;
            let r = Rect::from_bounds(bounds);
            let middle = r.center().x;
            // Down to the point it is as deep as half its width.
            let shoulder = r.bottom() - r.width() / 2.0;
            let outline = |d: f32| {
                [
                    v2(middle, r.bottom() - d * 1.5),
                    v2(r.left() + d, shoulder),
                    v2(r.left() + d, r.top() + d),
                    v2(r.right() - d, r.top() + d),
                    v2(r.right() - d, shoulder),
                    v2(middle, r.bottom() - d * 1.5),
                ]
            };
            let mut painter = Painter::new(window, cx);
            painter.polygon(&outline(0.0), skin.solid_or(skin.border).into());
            if let Some(Bevel { light, shade }) = skin.bevel {
                let inner = outline(1.5);
                painter.polyline(&inner[3..], 1.0, shade);
                painter.polyline(&inner[..4], 1.0, light);
                let first = (middle - f32::from(LINES) * STEP / 2.0).round();
                for line in 0..LINES {
                    let at = v2(first + f32::from(line) * STEP, r.top() + 4.0);
                    painter.rect(Rect::from_min_size(at, v2(1.0, LENGTH)), 0.0, light);
                    painter.rect(Rect::from_min_size(at + v2(1.0, 1.0), v2(1.0, LENGTH)), 0.0, shade);
                }
            }
            painter.polyline(&outline(0.5), 1.0, skin.border);
        },
    )
    .size_full()
}

impl<T: Clone + 'static> Render for Slider<T> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = filemar_ui_base::theme::chosen(cx);
        let p = filemar_ui_base::theme::palette(theme, window, cx);
        let focused = self.focus.is_focused(window);
        div()
            .id("slider")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .when(self.dragging, |d| d.child(super::drag::tracker(cx, Self::drag_to, Self::drag_end)))
            // Moved into view when a navigation key gives it the focus.
            .child({
                let focus = self.focus.clone();
                canvas(move |bounds, window, cx| reveal_on_arrival(&focus, bounds, window, cx), |_, _, _, _| {})
                    .absolute()
                    .size_full()
            })
            .flex()
            .items_center()
            .gap(px(12.0))
            .h(px(m::CONTROL_HEIGHT))
            .px(px(10.0))
            .rounded(px(p.control_radius()))
            .border_1()
            .border_color(if focused { mix(p.accent, p.content, 0.4) } else { gpui::transparent_black().into() })
            .child(self.paint_track(p))
            .child(div().min_w(px(56.0)).child(self.stops.current().text.clone()))
    }
}

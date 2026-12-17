//! A horizontal slider (Fluent): track with the filled part in the accent color, a round thumb and the value with
//! its unit on the right. It edits a [`Bounded`] value, which brings its range, step and unit. Drag or click to
//! change it, arrow keys step it while it has the focus. Emits [`SliderEvent::Changed`] while dragging and
//! [`SliderEvent::Committed`] when the value is final (release, click, key), so expensive work (saving the settings)
//! waits for the end.

use super::bounded::Bounded;
use filemar_core::keys::Key;
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    App, Bounds, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point, Render, Styled as _, Window, canvas, div,
    prelude::FluentBuilder as _, px,
};
use gpui_focus::reveal_on_arrival;
use std::cell::Cell;
use std::rc::Rc;

pub(crate) enum SliderEvent<T> {
    /// While dragging (the value is read when it is committed).
    Changed,
    Committed(T),
}

pub(crate) struct Slider<T> {
    value: T,
    width: f32,
    dragging: bool,
    focus: FocusHandle,
    /// Bounds of the track in the last frame (pointer → value).
    track: Rc<Cell<Bounds<Pixels>>>,
}

impl<T: Bounded> EventEmitter<SliderEvent<T>> for Slider<T> {}

impl<T: Bounded> Focusable for Slider<T> {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl<T: Bounded> Slider<T> {
    pub(crate) fn new(value: T, cx: &mut Context<Self>) -> Self {
        Slider {
            value,
            width: m::SETTINGS_CHOICE_WIDTH - 70.0,
            dragging: false,
            focus: cx.focus_handle().tab_stop(true),
            track: Rc::new(Cell::new(Bounds::default())),
        }
    }

    /// Follows a value changed elsewhere (no event).
    pub(crate) fn set_value(&mut self, value: T, cx: &mut Context<Self>) {
        if !self.dragging && self.value != value {
            self.value = value;
            cx.notify();
        }
    }

    fn value_at(&self, x: Pixels) -> T {
        let b = self.track.get();
        let w = f32::from(b.size.width).max(1.0);
        T::at_fraction(f32::from(x - b.origin.x) / w)
    }

    fn set(&mut self, v: T, commit: bool, cx: &mut Context<Self>) {
        let changed = v != self.value;
        self.value = v;
        if changed {
            cx.emit(SliderEvent::Changed);
        }
        if commit {
            cx.emit(SliderEvent::Committed(v));
        }
        cx.notify();
    }

    fn mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.dragging = true;
        let v = self.value_at(e.position.x);
        self.set(v, false, cx);
    }

    /// The pointer during a drag, anywhere in the window ([`super::drag::tracker`]).
    fn drag_to(&mut self, position: Point<Pixels>, _: &mut Window, cx: &mut Context<Self>) {
        if self.dragging {
            let v = self.value_at(position.x);
            self.set(v, false, cx);
        }
    }

    fn drag_end(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.dragging) {
            cx.emit(SliderEvent::Committed(self.value));
            cx.notify();
        }
    }

    fn key_down(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let v = match Key::of(&e.keystroke) {
            Some(Key::ArrowLeft | Key::ArrowDown) => self.value.stepped(-1),
            Some(Key::ArrowRight | Key::ArrowUp) => self.value.stepped(1),
            Some(Key::Home) => T::snapped(T::MIN),
            Some(Key::End) => T::snapped(T::MAX),
            Some(Key::PageUp) => self.value.stepped(4),
            Some(Key::PageDown) => self.value.stepped(-4),
            _ => return,
        };
        cx.stop_propagation();
        self.set(v, true, cx);
    }

    fn paint_track(&self, p: &Palette) -> impl IntoElement {
        let t = self.value.fraction();
        let track = self.track.clone();
        div()
            .relative()
            .flex_none()
            .w(px(self.width))
            .h(px(20.0))
            .child(canvas(move |bounds, _, _| track.set(bounds), |_, _, _, _| {}).absolute().size_full())
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(8.0))
                    .w_full()
                    .h(px(4.0))
                    .rounded(px(2.0))
                    .bg(mix(p.layer, p.text, 0.25)),
            )
            .child(
                div().absolute().left_0().top(px(8.0)).w(px(self.width * t)).h(px(4.0)).rounded(px(2.0)).bg(p.accent),
            )
            .child(
                div()
                    .absolute()
                    .top(px(0.0))
                    .left(px(self.width * t - 10.0))
                    .size(px(20.0))
                    .rounded(px(10.0))
                    .bg(p.content)
                    .border_1()
                    .border_color(mix(p.divider, p.text, 0.2))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().size(px(if self.dragging { 10.0 } else { 12.0 })).rounded(px(6.0)).bg(p.accent)),
            )
    }
}

impl<T: Bounded> Render for Slider<T> {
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
            .rounded(px(m::RADIUS_CONTROL as f32))
            .border_1()
            .border_color(if focused { mix(p.accent, p.content, 0.4) } else { gpui::transparent_black().into() })
            .child(self.paint_track(p))
            .child(div().min_w(px(56.0)).child(self.value.text()))
    }
}

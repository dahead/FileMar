//! A horizontal slider (Fluent): track with the filled part in the accent color, a round thumb and the value with
//! its unit on the right. Drag or click to change it, arrow keys step it while it has the focus. Emits
//! [`SliderEvent::Changed`] while dragging and [`SliderEvent::Committed`] when the value is final (release, click,
//! key), so expensive work (saving the settings) waits for the end.

use filemar_core::keys::Key;
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    App, Bounds, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point, Render, SharedString, Styled as _, Window, canvas,
    div, prelude::FluentBuilder as _, px,
};
use std::cell::Cell;
use std::rc::Rc;

pub(crate) enum SliderEvent {
    /// While dragging (the value is read when it is committed).
    Changed,
    Committed(i64),
}

pub(crate) struct Slider {
    value: i64,
    min: i64,
    max: i64,
    step: i64,
    suffix: SharedString,
    /// The suffix after the value 1 (" row" instead of " rows").
    suffix_one: SharedString,
    width: f32,
    dragging: bool,
    focus: FocusHandle,
    /// Bounds of the track in the last frame (pointer → value).
    track: Rc<Cell<Bounds<Pixels>>>,
}

impl EventEmitter<SliderEvent> for Slider {}

impl Focusable for Slider {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Slider {
    pub(crate) fn new(
        value: i64,
        min: i64,
        max: i64,
        step: i64,
        suffix: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) -> Self {
        let suffix = suffix.into();
        Slider {
            value: value.clamp(min, max),
            min,
            max,
            step: step.max(1),
            suffix_one: suffix.clone(),
            suffix,
            width: m::SETTINGS_CHOICE_WIDTH - 70.0,
            dragging: false,
            focus: cx.focus_handle().tab_stop(true),
            track: Rc::new(Cell::new(Bounds::default())),
        }
    }

    /// Follows a value changed elsewhere (no event).
    pub(crate) fn set_value(&mut self, value: i64, cx: &mut Context<Self>) {
        if !self.dragging && self.value != value {
            self.value = value.clamp(self.min, self.max);
            cx.notify();
        }
    }

    /// The unit after the value: `one` after 1, `other` after every other value.
    pub(crate) fn set_suffixes(&mut self, one: impl Into<SharedString>, other: impl Into<SharedString>) {
        self.suffix_one = one.into();
        self.suffix = other.into();
    }

    fn suffix_for(&self, value: i64) -> &str {
        if value == 1 { &self.suffix_one } else { &self.suffix }
    }

    fn snap(&self, v: i64) -> i64 {
        let steps = ((v - self.min) as f64 / self.step as f64).round() as i64;
        (self.min + steps * self.step).clamp(self.min, self.max)
    }

    fn value_at(&self, x: Pixels) -> i64 {
        let b = self.track.get();
        let w = f32::from(b.size.width).max(1.0);
        let t = (f32::from(x - b.origin.x) / w).clamp(0.0, 1.0);
        self.snap(self.min + ((self.max - self.min) as f32 * t).round() as i64)
    }

    fn set(&mut self, v: i64, commit: bool, cx: &mut Context<Self>) {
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
            Some(Key::ArrowLeft | Key::ArrowDown) => self.value - self.step,
            Some(Key::ArrowRight | Key::ArrowUp) => self.value + self.step,
            Some(Key::Home) => self.min,
            Some(Key::End) => self.max,
            Some(Key::PageUp) => self.value + self.step * 4,
            Some(Key::PageDown) => self.value - self.step * 4,
            _ => return,
        };
        cx.stop_propagation();
        let v = self.snap(v);
        self.set(v, true, cx);
    }

    fn paint_track(&self, p: &Palette) -> impl IntoElement {
        let t = if self.max > self.min { (self.value - self.min) as f32 / (self.max - self.min) as f32 } else { 0.0 };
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

impl Render for Slider {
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
            .flex()
            .items_center()
            .gap(px(12.0))
            .h(px(m::CONTROL_HEIGHT))
            .px(px(10.0))
            .rounded(px(m::RADIUS_CONTROL as f32))
            .border_1()
            .border_color(if focused { mix(p.accent, p.content, 0.4) } else { gpui::transparent_black().into() })
            .child(self.paint_track(p))
            .child(div().min_w(px(56.0)).child(format!("{}{}", self.value, self.suffix_for(self.value))))
    }
}

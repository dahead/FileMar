//! A number field (Fluent NumberBox): a text field for whole numbers in a range with − / + buttons; Up/Down step
//! the value while it has the focus. Typing something that is not a number in the range keeps the last valid value
//! and marks the field. It edits a [`Bounded`] value, which brings its range; emits [`NumberEvent::Changed`] with
//! every valid change.

use super::bounded::Bounded;
use super::{ForwardedKey, InputEvent, TextInput};
use filemar_ui_base::theme::Tone;
use filemar_ui_base::theme::look::{Dress as _, Part, State};
use filemar_ui_base::theme::{metrics as m, mix};
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};
use gpui_popup::Layer;

pub(crate) enum NumberEvent<T> {
    Changed(T),
    /// Enter / Esc in the field (the owner may treat them like in the rest of the dialog).
    Submit,
    Cancel,
}

pub(crate) struct NumberField<T> {
    input: Entity<TextInput>,
    value: T,
    invalid: bool,
    width: f32,
    _sub: Subscription,
}

impl<T: Bounded> EventEmitter<NumberEvent<T>> for NumberField<T> {}

impl<T: Bounded> Focusable for NumberField<T> {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }
}

impl<T: Bounded> NumberField<T> {
    /// A field on `layer` showing `value`.
    pub(crate) fn new(value: T, layer: Layer, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            let mut input = TextInput::new(window, cx).on_layer(layer);
            input.options_mut().forward_keys = true;
            input
        });
        input.update(cx, |i, cx| i.set_text(value.number().to_string(), cx));
        let sub = cx.subscribe(&input, |this, input, e: &InputEvent, cx| match e {
            InputEvent::Changed => {
                let parsed = input.read(cx).text().trim().parse::<i64>().ok().filter(|&n| T::holds(n));
                this.invalid = parsed.is_none();
                if let Some(v) = parsed.map(T::from_number)
                    && v != this.value
                {
                    this.value = v;
                    cx.emit(NumberEvent::Changed(v));
                }
                cx.notify();
            }
            InputEvent::Key(ForwardedKey::Up) => this.step(1, cx),
            InputEvent::Key(ForwardedKey::Down) => this.step(-1, cx),
            InputEvent::Submit => cx.emit(NumberEvent::Submit),
            InputEvent::Cancel => cx.emit(NumberEvent::Cancel),
            InputEvent::Blur => {
                // A field left with an invalid text shows the value in effect again.
                if this.invalid {
                    let text = this.value.number().to_string();
                    this.invalid = false;
                    this.input.update(cx, |i, cx| i.set_text(text, cx));
                }
            }
            InputEvent::Key(_) | InputEvent::BackTab | InputEvent::Paste => {}
        });
        NumberField { input, value, invalid: false, width: 120.0, _sub: sub }
    }

    /// The value in effect (the last valid one typed or stepped to).
    pub(crate) fn value(&self) -> T {
        self.value
    }

    /// Shows `value` (a value the owner set, e.g. from a preset); emits nothing.
    pub(crate) fn set_value(&mut self, value: T, cx: &mut Context<Self>) {
        self.value = value;
        self.invalid = false;
        self.input.update(cx, |i, cx| i.set_text(value.number().to_string(), cx));
        cx.notify();
    }

    fn step(&mut self, delta: i64, cx: &mut Context<Self>) {
        let v = self.value.stepped(delta);
        self.invalid = false;
        if v != self.value {
            self.value = v;
            cx.emit(NumberEvent::Changed(v));
        }
        self.input.update(cx, |i, cx| i.set_text(v.number().to_string(), cx));
        cx.notify();
    }
}

impl<T: Bounded> Render for NumberField<T> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = filemar_ui_base::theme::chosen(cx);
        let p = filemar_ui_base::theme::palette(theme, window, cx);
        let focused = self.input.read(cx).is_focused(window);
        let stepper = |id: &'static str, glyph: &'static str, delta: i64, enabled: bool| {
            div()
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .w(px(24.0))
                .h_full()
                .rounded(px(m::RADIUS_CONTROL as f32))
                .text_color(if enabled { p.text_secondary } else { p.text_tertiary })
                .when(enabled, |d| d.hover(|s| s.bg(mix(p.content, p.text, 0.08))))
                .child(glyph)
                .on_click(cx.listener(move |this, _, _, cx| this.step(delta, cx)))
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .w(px(self.width))
            .h(px(m::CONTROL_HEIGHT))
            .pl(px(10.0))
            .pr(px(2.0))
            .py(px(2.0))
            .rounded(px(m::RADIUS_CONTROL as f32))
            .border_1()
            .dress(&p.surface(Part::Field, if focused && !self.invalid { State::Focused } else { State::Rest }))
            .when(self.invalid, |d| d.border_color(Tone::Error.color(p)))
            .when(focused && !self.invalid, |d| d.border_b_2())
            .child(div().flex_1().min_w_0().child(self.input.clone()))
            .child(stepper("minus", "−", -1, self.value.number() > T::MIN))
            .child(stepper("plus", "+", 1, self.value.number() < T::MAX))
    }
}

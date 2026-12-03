//! A number field (Fluent NumberBox): a text field for whole numbers in a range with − / + buttons; Up/Down step
//! the value while it has the focus. Typing something that is not a number in the range keeps the last valid value
//! and marks the field. Emits [`NumberEvent::Changed`] with every valid change.

use super::{InputEvent, TextInput};
use filemar_ui_base::theme::Tone;
use filemar_ui_base::theme::{metrics as m, mix};
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};

pub(crate) enum NumberEvent {
    Changed(i64),
    /// Enter / Esc in the field (the owner may treat them like in the rest of the dialog).
    Submit,
    Cancel,
}

pub(crate) struct NumberField {
    input: Entity<TextInput>,
    value: i64,
    min: i64,
    max: i64,
    invalid: bool,
    width: f32,
    _sub: Subscription,
}

impl EventEmitter<NumberEvent> for NumberField {}

impl Focusable for NumberField {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }
}

impl NumberField {
    pub(crate) fn new(value: i64, min: i64, max: i64, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            let mut input = TextInput::new(window, cx);
            input.options_mut().forward_keys = true;
            input
        });
        input.update(cx, |i, cx| i.set_text(value.to_string(), cx));
        let sub = cx.subscribe(&input, |this, input, e: &InputEvent, cx| match e {
            InputEvent::Changed => {
                let parsed =
                    input.read(cx).text().trim().parse::<i64>().ok().filter(|v| (this.min..=this.max).contains(v));
                this.invalid = parsed.is_none();
                if let Some(v) = parsed
                    && v != this.value
                {
                    this.value = v;
                    cx.emit(NumberEvent::Changed(v));
                }
                cx.notify();
            }
            InputEvent::Key(filemar_ui_base::keys::Key::ArrowUp) => this.step(1, cx),
            InputEvent::Key(filemar_ui_base::keys::Key::ArrowDown) => this.step(-1, cx),
            InputEvent::Submit => cx.emit(NumberEvent::Submit),
            InputEvent::Cancel => cx.emit(NumberEvent::Cancel),
            InputEvent::Blur => {
                // A field left with an invalid text shows the value in effect again.
                if this.invalid {
                    let text = this.value.to_string();
                    this.invalid = false;
                    this.input.update(cx, |i, cx| i.set_text(text, cx));
                }
            }
            InputEvent::Key(_) | InputEvent::BackTab | InputEvent::Paste => {}
        });
        NumberField { input, value: value.clamp(min, max), min, max, invalid: false, width: 120.0, _sub: sub }
    }

    /// The value in effect (the last valid one typed or stepped to).
    pub(crate) fn value(&self) -> i64 {
        self.value
    }

    fn step(&mut self, delta: i64, cx: &mut Context<Self>) {
        let v = (self.value + delta).clamp(self.min, self.max);
        self.invalid = false;
        if v != self.value {
            self.value = v;
            cx.emit(NumberEvent::Changed(v));
        }
        self.input.update(cx, |i, cx| i.set_text(v.to_string(), cx));
        cx.notify();
    }
}

impl Render for NumberField {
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
            .bg(p.content)
            .border_1()
            .border_color(if self.invalid { Tone::Error.color(p) } else { mix(p.divider, p.text, 0.15) })
            .when(focused && !self.invalid, |d| d.border_b_2().border_color(p.accent))
            .child(div().flex_1().min_w_0().child(self.input.clone()))
            .child(stepper("minus", "−", -1, self.value > self.min))
            .child(stepper("plus", "+", 1, self.value < self.max))
    }
}

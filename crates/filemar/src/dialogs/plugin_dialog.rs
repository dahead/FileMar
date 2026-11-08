//! A plugin's dialog (API 0.3), drawn by filemar from its description: a message, a question with buttons, a text
//! field or a list to pick one entry from. Enter takes the default (first) button, Esc and the close button
//! cancel; the answer goes back to the plugin as an event.

use crate::shared::Shared;
use crate::theme::{metrics as m, mix};
use crate::widgets::{self, InputEvent, TextInput, controls, modal};
use filemar_core::i18n::t;
use filemar_plugin_api::abi::{DIALOG_CHOICE, DIALOG_INPUT, DIALOG_MESSAGE};
use filemar_plugin_host::client::Dialog;
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};

/// The answer: the button (`None`: cancelled), the text of a text field, the chosen entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogAnswer {
    pub button: Option<usize>,
    pub text: String,
    pub choice: Option<usize>,
}

pub struct PluginDialog {
    dialog: Dialog,
    /// The plugin's name, shown under the title.
    source: SharedString,
    buttons: Vec<SharedString>,
    input: Option<Entity<TextInput>>,
    choice: usize,
    focus: FocusHandle,
}

impl EventEmitter<DialogAnswer> for PluginDialog {}

impl Focusable for PluginDialog {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.input {
            Some(input) => input.read(cx).focus_handle(cx),
            None => self.focus.clone(),
        }
    }
}

impl PluginDialog {
    pub fn new(dialog: Dialog, source: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut buttons: Vec<SharedString> = dialog.buttons.iter().cloned().map(SharedString::from).collect();
        if buttons.is_empty() {
            buttons.push(t("OK").into());
            if dialog.kind != DIALOG_MESSAGE {
                buttons.push(t("Cancel").into());
            }
        }
        let input = (dialog.kind == DIALOG_INPUT).then(|| {
            let input = cx.new(|cx| {
                let mut input = TextInput::new(window, cx).with_placeholder(dialog.placeholder.clone());
                input.set_text(&dialog.value, cx);
                input.select_all(cx);
                input
            });
            cx.subscribe(&input, |this, _, e: &InputEvent, cx| match e {
                InputEvent::Submit => this.answer(Some(0), cx),
                InputEvent::Cancel => this.answer(None, cx),
                _ => {}
            })
            .detach();
            input
        });
        let choice = dialog.selected as usize;
        Self { dialog, source: source.into(), buttons, input, choice, focus: cx.focus_handle() }
    }

    /// The answer for the close button and Esc.
    pub fn cancelled(&self) -> DialogAnswer {
        DialogAnswer { button: None, text: String::new(), choice: None }
    }

    fn answer(&mut self, button: Option<usize>, cx: &mut Context<Self>) {
        // The last of several buttons of a question is its cancel button, like Esc.
        let text = self.input.as_ref().map(|i| i.read(cx).text().to_owned()).unwrap_or_default();
        let choice = (self.dialog.kind == DIALOG_CHOICE && button.is_some()).then_some(self.choice);
        cx.emit(DialogAnswer { button, text: if button.is_some() { text } else { String::new() }, choice });
    }

    fn key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) {
        let last = self.dialog.choices.len().saturating_sub(1);
        match e.keystroke.key.as_str() {
            "enter" => self.answer(Some(0), cx),
            "escape" => self.answer(None, cx),
            "up" if self.dialog.kind == DIALOG_CHOICE => self.choice = self.choice.saturating_sub(1),
            "down" if self.dialog.kind == DIALOG_CHOICE => self.choice = (self.choice + 1).min(last),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for PluginDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = crate::theme::palette(Shared::get(cx).settings.theme, window);
        let buttons: Vec<_> = self
            .buttons
            .iter()
            .enumerate()
            .map(|(i, label)| {
                let b = if i == 0 {
                    widgets::primary_button(("plugin_answer", i), label.clone(), p)
                } else {
                    widgets::button(("plugin_answer", i), label.clone(), p)
                };
                b.on_click(cx.listener(move |this, _, _, cx| this.answer(Some(i), cx))).into_any_element()
            })
            .collect();
        let text_color = if self.dialog.error { controls::error_color(p) } else { p.text_secondary };
        let mut frame = modal::dialog_frame(m::CONFIRM_WIDTH, p)
            .id("plugin_dialog")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| this.key(e, cx)))
            .child(controls::heading(self.dialog.title.clone(), m::FONT_HEADING))
            .child(div().text_size(px(m::FONT_SMALL)).text_color(p.text_tertiary).child(self.source.clone()))
            .when(!self.dialog.text.is_empty(), |d| {
                d.child(div().mt(px(8.0)).text_color(text_color).child(self.dialog.text.clone()))
            });
        if let Some(input) = &self.input {
            frame = frame.child(div().mt(px(10.0)).child(widgets::text_field(input, p, window, cx)));
        }
        if self.dialog.kind == DIALOG_CHOICE {
            let mut list = controls::group_box(p).mt(px(10.0)).py(px(4.0)).flex().flex_col();
            for (i, choice) in self.dialog.choices.iter().enumerate() {
                let selected = i == self.choice;
                list = list.child(
                    div()
                        .id(("plugin_choice", i))
                        .px(px(10.0))
                        .h(px(m::LIST_ROW_HEIGHT))
                        .flex()
                        .items_center()
                        .rounded(px(m::RADIUS_CONTROL as f32))
                        .when(selected, |d| d.bg(mix(p.popup, p.accent, 0.22)))
                        .hover(|s| s.bg(mix(p.popup, p.text, 0.06)))
                        .child(choice.clone())
                        .on_click(cx.listener(move |this, e: &gpui::ClickEvent, _, cx| {
                            this.choice = i;
                            if e.click_count() > 1 {
                                this.answer(Some(0), cx);
                            }
                            cx.notify();
                        })),
                );
            }
            frame = frame.child(list);
        }
        frame.child(modal::button_row(buttons))
    }
}

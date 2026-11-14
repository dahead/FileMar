//! A plugin's dialog (API 0.3), drawn by filemar from its description: a message, a question with buttons, a text
//! field, a list to pick one entry from or a form (API 0.9, [`super::plugin_form`]). Enter takes the default (first)
//! button; Esc, the close button and the dialog's cancel button ([`cancel_button`]) cancel; the answer goes back to
//! the plugin as an event.

use super::plugin_form::Form;
use crate::shared::Shared;
use crate::theme::{metrics as m, mix};
use crate::widgets::{self, InputEvent, TextInput, controls, modal};
use filemar_core::i18n::t;
use filemar_core::secret::Secret;
use filemar_plugin_api::abi::{DIALOG_BUSY, DIALOG_CHOICE, DIALOG_ERROR, DIALOG_INPUT, DIALOG_MESSAGE};
use filemar_plugin_host::client::Dialog;
use filemar_plugin_host::protocol::DIALOG_FORM;
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Render, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, prelude::FluentBuilder as _, px,
};
use std::rc::Rc;

/// The answer: the button (`None`: cancelled), the text of a text field, the chosen entry, a form's values (none
/// when cancelled); `stays`: the form stays open (`keep_open`), busy until the plugin says what happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogAnswer {
    pub button: Option<usize>,
    pub text: String,
    pub choice: Option<usize>,
    /// Overwritten when dropped (passwords among them).
    pub values: Vec<(String, Secret)>,
    pub stays: bool,
}

/// What a form kept open does with its last answer (`host.dialog_state`).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Waiting {
    /// Nothing: it can be answered.
    Idle,
    /// The plugin works with the answer: the text says with what (empty: just the busy indicator).
    Busy(String),
    /// The answer failed: the reason.
    Error(String),
}

/// The index of the cancel button of a dialog of `kind` with `buttons` buttons: the last of several buttons of a
/// question, a text field or a list (filemar's own "Cancel" as well as the plugin's last button). A message has
/// none: its buttons only close it.
pub fn cancel_button(kind: u32, buttons: usize) -> Option<usize> {
    (kind != DIALOG_MESSAGE && buttons >= 2).then(|| buttons - 1)
}

pub struct PluginDialog {
    dialog: Dialog,
    /// The plugin's name, shown under the title.
    source: SharedString,
    buttons: Vec<SharedString>,
    input: Option<Entity<TextInput>>,
    choice: usize,
    /// The list's scroll position (a long list scrolls; Up / Down keep the highlighted entry in view).
    choices_scroll: ScrollHandle,
    /// A form's fields.
    pub(super) form: Option<Form>,
    /// Gets a live field's id and value when it changes (a form).
    pub(super) on_change: Option<OnChange>,
    /// A form kept open: busy with its answer, or why the answer failed.
    waiting: Waiting,
    /// The dialog's id and the id of the plugin that shows it.
    id: u64,
    plugin: String,
    focus: FocusHandle,
}

/// Gets a live field's id and value when it changes.
type OnChange = Rc<dyn Fn(&str, &str, &mut App)>;

/// A form as the self-test sees it.
pub struct BenchForm {
    pub fields: usize,
    pub values: Vec<(String, Secret)>,
    /// Why the default button is off.
    pub problem: Option<String>,
    /// `busy: <text>`, `error: <text>` or empty.
    pub state: String,
}

/// Entries of a list shown at once; Page Up / Page Down move by as many.
const CHOICE_PAGE: usize = 10;

impl EventEmitter<DialogAnswer> for PluginDialog {}

impl Focusable for PluginDialog {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match (&self.input, &self.form) {
            (Some(input), _) => input.read(cx).focus_handle(cx),
            (None, Some(form)) => form.first_focus(cx).unwrap_or_else(|| self.focus.clone()),
            (None, None) => self.focus.clone(),
        }
    }
}

impl PluginDialog {
    /// The dialog `id` of the plugin `plugin` (its id) named `source`.
    pub fn new(
        dialog: Dialog,
        id: u64,
        plugin: &str,
        source: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut dialog = dialog;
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
        let choice = (dialog.selected as usize).min(dialog.choices.len().saturating_sub(1));
        let choices_scroll = ScrollHandle::new();
        choices_scroll.scroll_to_item(choice);
        let form = (dialog.kind == DIALOG_FORM)
            .then(|| Form::new(std::mem::take(&mut dialog.fields), plugin, &dialog.title, window, cx));
        Self {
            dialog,
            source: source.into(),
            buttons,
            input,
            choice,
            choices_scroll,
            form,
            on_change: None,
            waiting: Waiting::Idle,
            id,
            plugin: plugin.to_owned(),
            focus: cx.focus_handle(),
        }
    }

    /// Whether this is the dialog `id` of `plugin`.
    pub fn is(&self, id: u64, plugin: &str) -> bool {
        self.id == id && self.plugin == plugin
    }

    /// `on_change` gets a live field's id and value when it changes.
    pub fn set_on_change(&mut self, on_change: impl Fn(&str, &str, &mut App) + 'static) {
        self.on_change = Some(Rc::new(on_change));
    }

    /// The plugin's error for a field of the form (empty: none).
    pub fn set_field_error(&mut self, field: &str, text: &str, cx: &mut Context<Self>) {
        if self.form.as_mut().is_some_and(|f| f.set_plugin_error(field, text)) {
            cx.notify();
        }
    }

    /// The plugin's word on a form kept open: busy (`DIALOG_BUSY`) or failed (`DIALOG_ERROR`) with `text`.
    pub fn set_state(&mut self, state: u32, text: &str, cx: &mut Context<Self>) {
        self.waiting = match state {
            DIALOG_BUSY => Waiting::Busy(text.to_owned()),
            DIALOG_ERROR => Waiting::Error(text.to_owned()),
            _ => return,
        };
        cx.notify();
    }

    /// A field of the form changed: the reason the last answer failed no longer applies.
    pub(super) fn clear_failure(&mut self) {
        if matches!(self.waiting, Waiting::Error(_)) {
            self.waiting = Waiting::Idle;
        }
    }

    fn busy(&self) -> bool {
        matches!(self.waiting, Waiting::Busy(_))
    }

    /// The answer for the close button and Esc.
    pub fn cancelled(&self) -> DialogAnswer {
        DialogAnswer { button: None, text: String::new(), choice: None, values: Vec::new(), stays: false }
    }

    pub(super) fn answer(&mut self, button: Option<usize>, cx: &mut Context<Self>) {
        let cancel = cancel_button(self.dialog.kind, self.buttons.len());
        // While the plugin works with the last answer only cancelling answers.
        if self.busy() && button.is_some() && button != cancel {
            return;
        }
        // A form with a wrong field is not answered with its default button: every error shows instead.
        if button == Some(0)
            && let Some(form) = &mut self.form
            && form.problem(cx).is_some()
        {
            form.tried();
            cx.notify();
            return;
        }
        // The cancel button answers like Esc: no button, no text, no choice.
        let button = button.filter(|&b| Some(b) != cancel);
        let text = self.input.as_ref().map(|i| i.read(cx).text().to_owned()).unwrap_or_default();
        let choice = (self.dialog.kind == DIALOG_CHOICE && button.is_some()).then_some(self.choice);
        let values = match (&self.form, button) {
            (Some(form), Some(_)) => form.values(cx),
            _ => Vec::new(),
        };
        let stays = self.dialog.keep_open && button.is_some();
        if stays {
            self.waiting = Waiting::Busy(String::new());
            cx.notify();
        }
        let text = if button.is_some() { text } else { String::new() };
        cx.emit(DialogAnswer { button, text, choice, values, stays });
    }

    fn key(&mut self, e: &KeyDownEvent, window: &Window, cx: &mut Context<Self>) {
        let last = self.dialog.choices.len().saturating_sub(1);
        let choice = self.dialog.kind == DIALOG_CHOICE;
        match e.keystroke.key.as_str() {
            "enter" if !widgets::focus::on_button(window) => self.answer(Some(0), cx),
            "escape" => self.answer(None, cx),
            "up" if choice => self.choice = self.choice.saturating_sub(1),
            "down" if choice => self.choice = (self.choice + 1).min(last),
            "pageup" if choice => self.choice = self.choice.saturating_sub(CHOICE_PAGE),
            "pagedown" if choice => self.choice = (self.choice + CHOICE_PAGE).min(last),
            "home" if choice => self.choice = 0,
            "end" if choice => self.choice = last,
            _ => return,
        }
        if choice {
            self.choices_scroll.scroll_to_item(self.choice);
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// The highlighted entry of a list (self-test).
    pub fn bench_choice(&self) -> usize {
        self.choice
    }

    /// A form's number of fields, its values now and why its default button is off (self-test).
    pub fn bench_form(&self, cx: &App) -> Option<BenchForm> {
        let state = match &self.waiting {
            Waiting::Idle => String::new(),
            Waiting::Busy(text) => format!("busy: {text}"),
            Waiting::Error(text) => format!("error: {text}"),
        };
        self.form.as_ref().map(|f| BenchForm { fields: f.len(), values: f.values(cx), problem: f.problem(cx), state })
    }

    /// How far the list is scrolled (self-test): 0 at the top.
    pub fn bench_choices_offset(&self) -> f32 {
        -f32::from(self.choices_scroll.offset().y)
    }
}

impl PluginDialog {
    /// The buttons, and left of them why the default button is off (a wrong field), that the plugin works with the
    /// answer (only Cancel on) or why the answer failed.
    fn buttons(&self, p: &crate::theme::Palette, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let problem = self.form.as_ref().and_then(|f| f.problem(cx));
        let (busy, cancel) = (self.busy(), cancel_button(self.dialog.kind, self.buttons.len()));
        let mut buttons: Vec<_> = self
            .buttons
            .iter()
            .enumerate()
            .map(|(i, label)| {
                if (busy && Some(i) != cancel) || (i == 0 && problem.is_some()) {
                    return controls::disabled_button(("plugin_answer", i), label.clone(), p).into_any_element();
                }
                let b = if i == 0 {
                    widgets::primary_button(("plugin_answer", i), label.clone(), p)
                } else {
                    widgets::button(("plugin_answer", i), label.clone(), p)
                };
                b.on_click(cx.listener(move |this, _, _, cx| this.answer(Some(i), cx))).into_any_element()
            })
            .collect();
        let small = || div().flex_1().flex().items_center().gap(px(8.0)).text_size(px(m::FONT_SMALL));
        let status = match (&self.waiting, problem) {
            (Waiting::Busy(text), _) => Some(
                small()
                    .text_color(p.text_secondary)
                    .child(controls::busy_indicator(m::PLUGIN_FORM_BUSY_WIDTH, p))
                    .child(text.clone()),
            ),
            (_, Some(problem)) => Some(small().text_color(controls::error_color(p)).child(problem)),
            (Waiting::Error(error), None) => Some(small().text_color(controls::error_color(p)).child(error.clone())),
            (Waiting::Idle, None) => None,
        };
        if let Some(status) = status {
            buttons.insert(0, status.into_any_element());
        }
        buttons
    }
}

impl Render for PluginDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = crate::theme::palette(Shared::get(cx).settings.theme, window);
        let buttons = self.buttons(p, cx);
        let text_color = if self.dialog.error { controls::error_color(p) } else { p.text_secondary };
        let width = if self.form.is_some() { m::PLUGIN_FORM_WIDTH } else { m::CONFIRM_WIDTH };
        let mut frame = modal::dialog_frame(width, p)
            .id("plugin_dialog")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| this.key(e, window, cx)))
            .child(controls::heading(self.dialog.title.clone(), m::FONT_HEADING))
            .child(div().text_size(px(m::FONT_SMALL)).text_color(p.text_tertiary).child(self.source.clone()))
            .when(!self.dialog.text.is_empty(), |d| {
                d.child(div().mt(px(8.0)).text_color(text_color).child(self.dialog.text.clone()))
            });
        if let Some(input) = &self.input {
            frame = frame.child(div().mt(px(10.0)).child(widgets::text_field(input, p, window, cx)));
        }
        if self.form.is_some() {
            frame = frame.child(super::plugin_form_view::render(self, p, window, cx));
        }
        if self.dialog.kind == DIALOG_CHOICE {
            // A long list scrolls inside the dialog; the highlighted entry stays in view.
            let mut list = div()
                .id("plugin_choices")
                .flex()
                .flex_col()
                .max_h(px(CHOICE_PAGE as f32 * m::LIST_ROW_HEIGHT))
                .overflow_y_scroll()
                .track_scroll(&self.choices_scroll);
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
            frame = frame.child(controls::group_box(p).mt(px(10.0)).py(px(4.0)).child(list));
        }
        frame.child(modal::button_row(buttons))
    }
}

#[cfg(test)]
mod tests {
    use super::cancel_button;
    use filemar_plugin_api::abi::{DIALOG_CHOICE, DIALOG_INPUT, DIALOG_MESSAGE, DIALOG_QUESTION};

    #[test]
    fn the_last_of_several_buttons_cancels() {
        // filemar's own OK / Cancel of a text field and of a list.
        assert_eq!(cancel_button(DIALOG_INPUT, 2), Some(1));
        assert_eq!(cancel_button(DIALOG_CHOICE, 2), Some(1));
        // A plugin's buttons: the last one, however many there are.
        assert_eq!(cancel_button(DIALOG_QUESTION, 2), Some(1));
        assert_eq!(cancel_button(DIALOG_QUESTION, 3), Some(2));
        // A single button is the default button, and a message has no cancel button.
        assert_eq!(cancel_button(DIALOG_QUESTION, 1), None);
        assert_eq!(cancel_button(DIALOG_MESSAGE, 1), None);
        assert_eq!(cancel_button(DIALOG_MESSAGE, 2), None);
    }
}

//! Questions: a title, a sentence and buttons, the first one the default (Enter), the last one the cancel button
//! (Esc); a question about something that cannot be undone makes the cancel button the default
//! ([`Confirm::dangerous`]). Tab reaches every button. Used for "Open 42 files?", "Close 5 tabs?" and "A file
//! operation is still running"; build them with [`Confirm::open_files`], [`Confirm::close_tabs`] and
//! [`Confirm::exit_while_busy`].

use crate::app_state::settings_store::SettingsStore;
use crate::widgets::{button, modal, primary_button};
use crate::widgets::{controls, focus};
use filemar_core::keys::Key;
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::theme::metrics as m;
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

/// The chosen button (index into the buttons; the last one is also Esc and a click outside).
pub(crate) struct Chosen(pub(crate) usize);

pub(crate) struct Confirm {
    title: SharedString,
    text: SharedString,
    /// Default first, cancel last.
    buttons: Vec<SharedString>,
    /// The button Enter chooses, drawn as the primary one.
    default: usize,
    width: f32,
    focus: FocusHandle,
}

impl EventEmitter<Chosen> for Confirm {}

impl Focusable for Confirm {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Confirm {
    pub(crate) fn new(
        title: impl Into<SharedString>,
        text: impl Into<SharedString>,
        buttons: Vec<SharedString>,
        cx: &mut Context<Self>,
    ) -> Self {
        Confirm {
            title: title.into(),
            text: text.into(),
            buttons,
            default: 0,
            width: m::CONFIRM_WIDTH,
            focus: cx.focus_handle(),
        }
    }

    /// The answer cannot be undone (deleting for good): Enter chooses the cancel button.
    pub(crate) fn dangerous(mut self) -> Self {
        self.default = self.cancel_index();
        self
    }

    /// The index of the cancel button.
    pub(crate) fn cancel_index(&self) -> usize {
        self.buttons.len().saturating_sub(1)
    }

    /// "Open 42 files?" – 0 opens, 1 cancels.
    pub(crate) fn open_files(count: usize, cx: &mut Context<Self>) -> Self {
        Self::new(
            tf!("dialog.open_files_confirm", count),
            t("dialog.each_file_opens_default"),
            vec![tf!("dialog.open_files", count).into(), t("common.cancel").into()],
            cx,
        )
    }

    /// Quitting while file operations run – 0 quits when they are done, 1 cancels them and quits, 2 stays.
    pub(crate) fn exit_while_busy(running: usize, cx: &mut Context<Self>) -> Self {
        let title = if running == 1 {
            t("dialog.file_operation_still_running").to_owned()
        } else {
            tf!("dialog.file_operations_still_running", running)
        };
        let mut this = Self::new(
            title,
            t("dialog.filemar_can_quit_when"),
            vec![
                t("dialog.quit_when_finished").into(),
                t("dialog.cancel_quit").into(),
                t("dialog.keep_filemar_open").into(),
            ],
            cx,
        );
        this.width += 80.0;
        this
    }
}

impl Render for Confirm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
        let buttons = self.buttons.iter().enumerate().map(|(i, label)| {
            let b = if i == self.default {
                primary_button(("answer", i), label.clone(), p)
            } else {
                button(("answer", i), label.clone(), p)
            };
            b.on_click(cx.listener(move |_, _, _, cx| cx.emit(Chosen(i)))).into_any_element()
        });
        modal::dialog_frame(self.width, p)
            .id("confirm")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| match Key::of(&e.keystroke) {
                // Enter on a focused button clicks that button.
                Some(Key::Enter) if !focus::on_button(window) => {
                    cx.stop_propagation();
                    cx.emit(Chosen(this.default));
                }
                Some(Key::Escape) => {
                    cx.stop_propagation();
                    cx.emit(Chosen(this.cancel_index()));
                }
                _ => {}
            }))
            .child(controls::heading(self.title.clone(), m::FONT_HEADING))
            .child(div().mt(px(6.0)).text_color(p.text_secondary).child(self.text.clone()))
            .child(modal::button_row(buttons.collect::<Vec<_>>()))
    }
}

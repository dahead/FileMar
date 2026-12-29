//! Questions: a title, a sentence and buttons, each standing for one answer of the question's answer type, the
//! first one the default (Enter), the last one the cancel button (Esc); a question about something that cannot be
//! undone makes the cancel button the default ([`Confirm::dangerous`]). Tab reaches every button. Most questions
//! are "do it or not" ([`Proceed`], [`Confirm::proceed`]); "Open 42 files?" and "A file operation is still running"
//! are built by [`Confirm::open_files`] and [`Confirm::exit_while_busy`].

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

/// How many lines a question may take.
const TITLE_LINES: usize = 4;

/// The answer of the chosen button (the cancel button's is also Esc's and the close button's).
pub(crate) struct Chosen<A>(pub(crate) A);

/// The answer of a question that does one thing or nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Proceed {
    Go,
    Cancel,
}

/// The answer to quitting while file operations run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BusyExit {
    /// Quit when they are done.
    WhenDone,
    /// Cancel them and quit.
    CancelAndQuit,
    Stay,
}

pub(crate) struct Confirm<A> {
    title: SharedString,
    text: SharedString,
    /// Default first, cancel last.
    buttons: Vec<(SharedString, A)>,
    /// The button Enter chooses, drawn as the primary one.
    default: usize,
    width: f32,
    focus: FocusHandle,
}

impl<A: 'static> EventEmitter<Chosen<A>> for Confirm<A> {}

impl<A: 'static> Focusable for Confirm<A> {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl<A: Copy + 'static> Confirm<A> {
    /// A question with `buttons` (default first, cancel last), each with its label and answer.
    pub(crate) fn new(
        title: impl Into<SharedString>,
        text: impl Into<SharedString>,
        buttons: Vec<(SharedString, A)>,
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
    fn cancel_index(&self) -> usize {
        self.buttons.len().saturating_sub(1)
    }

    /// The answer of the cancel button (Esc, the close button); `None` only for a question without buttons.
    pub(crate) fn cancel_answer(&self) -> Option<A> {
        self.buttons.last().map(|(_, a)| *a)
    }

    /// The answer of button `i`.
    fn answer(&self, i: usize) -> Option<Chosen<A>> {
        self.buttons.get(i).map(|(_, a)| Chosen(*a))
    }
}

impl Confirm<Proceed> {
    /// "Do it?": the button `go` and Cancel.
    pub(crate) fn proceed(
        title: impl Into<SharedString>,
        text: impl Into<SharedString>,
        go: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::with_cancel(title, text, go, t("common.cancel"), cx)
    }

    /// The same with another word than Cancel on the cancel button ("Not now").
    pub(crate) fn with_cancel(
        title: impl Into<SharedString>,
        text: impl Into<SharedString>,
        go: impl Into<SharedString>,
        cancel: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::new(title, text, vec![(go.into(), Proceed::Go), (cancel.into(), Proceed::Cancel)], cx)
    }

    /// "Open 42 files?"
    pub(crate) fn open_files(count: usize, cx: &mut Context<Self>) -> Self {
        Self::proceed(
            tf!("dialog.open_files_confirm", count),
            t("dialog.each_file_opens_default"),
            tf!("dialog.open_files", count),
            cx,
        )
    }
}

impl Confirm<BusyExit> {
    /// Quitting while file operations run.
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
                (t("dialog.quit_when_finished").into(), BusyExit::WhenDone),
                (t("dialog.cancel_quit").into(), BusyExit::CancelAndQuit),
                (t("dialog.keep_filemar_open").into(), BusyExit::Stay),
            ],
            cx,
        );
        this.width += 80.0;
        this
    }
}

impl<A: Copy + 'static> Render for Confirm<A> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
        let buttons = self.buttons.iter().enumerate().map(|(i, (label, answer))| {
            let b = if i == self.default {
                primary_button(("answer", i), label.clone(), p)
            } else {
                button(("answer", i), label.clone(), p)
            };
            let answer = *answer;
            b.on_click(cx.listener(move |_, _, _, cx| cx.emit(Chosen(answer)))).into_any_element()
        });
        let content = div()
            .flex()
            .flex_col()
            // A question names files: it wraps instead of losing its end.
            .child(
                controls::heading(self.title.clone(), m::FONT_HEADING, p).whitespace_normal().line_clamp(TITLE_LINES),
            )
            .child(div().mt(px(p.look.sizes().titles.below)).text_color(p.text_secondary).child(self.text.clone()))
            .child(modal::button_row(buttons.collect::<Vec<_>>(), p));
        modal::question_frame(self.width, content, p, cx).id("confirm").track_focus(&self.focus).on_key_down(
            cx.listener(|this, e: &KeyDownEvent, window, cx| match Key::of(&e.keystroke) {
                // Enter on a focused button clicks that button.
                Some(Key::Enter) if !focus::on_button(window) => {
                    cx.stop_propagation();
                    if let Some(chosen) = this.answer(this.default) {
                        cx.emit(chosen);
                    }
                }
                Some(Key::Escape) => {
                    cx.stop_propagation();
                    if let Some(chosen) = this.answer(this.cancel_index()) {
                        cx.emit(chosen);
                    }
                }
                _ => {}
            }),
        )
    }
}

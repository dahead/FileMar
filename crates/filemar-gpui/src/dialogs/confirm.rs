//! Questions: a title, a sentence and buttons, the first one the default (Enter), the last one the cancel button
//! (Esc). Used for "Open 42 files?", "Close 5 tabs?" and "A file operation is still running"; build them with
//! [`Confirm::open_files`], [`Confirm::close_tabs`] and [`Confirm::exit_while_busy`].

use crate::commands::{Cmd, Command};
use crate::shared::Shared;
use crate::theme::metrics as m;
use crate::widgets::controls;
use crate::widgets::{button, modal, primary_button};
use filemar_core::i18n::t;
use filemar_core::tf;
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

/// The chosen button (index into the buttons; the last one is also Esc and a click outside).
pub struct Chosen(pub usize);

pub struct Confirm {
    title: SharedString,
    text: SharedString,
    /// Default first, cancel last.
    buttons: Vec<SharedString>,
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
    pub fn new(
        title: impl Into<SharedString>,
        text: impl Into<SharedString>,
        buttons: Vec<SharedString>,
        cx: &mut Context<Self>,
    ) -> Self {
        Confirm { title: title.into(), text: text.into(), buttons, width: m::CONFIRM_WIDTH, focus: cx.focus_handle() }
    }

    /// The index of the cancel button.
    pub fn cancel_index(&self) -> usize {
        self.buttons.len().saturating_sub(1)
    }

    /// "Open 42 files?" – 0 opens, 1 cancels.
    pub fn open_files(count: usize, cx: &mut Context<Self>) -> Self {
        Self::new(
            tf!("Open {} files?", count),
            t("Each file opens in its default application."),
            vec![tf!("Open {} files", count).into(), t("Cancel").into()],
            cx,
        )
    }

    /// "Close 5 tabs?" – 0 closes them, 1 keeps them.
    pub fn close_tabs(count: usize, cx: &mut Context<Self>) -> Self {
        let text = match Command::get(Cmd::ReopenClosedTab).shortcut_label() {
            Some(keys) => tf!("Closed tabs can be reopened with {}.", keys),
            None => t("Closed tabs can be reopened with “Reopen closed tab”.").to_owned(),
        };
        Self::new(tf!("Close {} tabs?", count), text, vec![tf!("Close {} tabs", count).into(), t("Cancel").into()], cx)
    }

    /// Quitting while file operations run – 0 quits when they are done, 1 cancels them and quits, 2 stays.
    pub fn exit_while_busy(running: usize, cx: &mut Context<Self>) -> Self {
        let title = if running == 1 {
            t("A file operation is still running").to_owned()
        } else {
            tf!("{} file operations are still running", running)
        };
        let mut this = Self::new(
            title,
            t("filemar can quit when they are done, or cancel them now. Files already copied or moved stay."),
            vec![t("Quit when finished").into(), t("Cancel and quit").into(), t("Keep filemar open").into()],
            cx,
        );
        this.width += 80.0;
        this
    }
}

impl Render for Confirm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = crate::theme::palette(Shared::get(cx).settings.theme, window);
        let buttons = self.buttons.iter().enumerate().map(|(i, label)| {
            let b = if i == 0 {
                primary_button(("answer", i), label.clone(), p)
            } else {
                button(("answer", i), label.clone(), p)
            };
            b.on_click(cx.listener(move |_, _, _, cx| cx.emit(Chosen(i)))).into_any_element()
        });
        modal::dialog_frame(self.width, p)
            .id("confirm")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| match e.keystroke.key.as_str() {
                "enter" => {
                    cx.stop_propagation();
                    cx.emit(Chosen(0));
                }
                "escape" => {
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

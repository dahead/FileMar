//! "Select by pattern …": a name pattern (`*.jpg; *.png`) for the active list, and whether the matching items are
//! selected or deselected. While typing the dialog says how many shown items match; the button names the action and
//! the count, and stays disabled (with the reason next to the field) while nothing matches.

use crate::app_state::settings_store::SettingsStore;
use crate::list::FileList;
use crate::widgets::{self, InputEvent, TextInput, controls, modal};
use filemar_core::keys::Key;
use filemar_fs::listing::NamePatterns;
use filemar_i18n::t;
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::theme::Tone;
use filemar_ui_base::theme::metrics as m;
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

/// The dialog's answer.
pub(crate) enum PatternEvent {
    Cancel,
    /// Apply `pattern` (select, or deselect with `select = false`).
    Apply {
        pattern: String,
        select: bool,
    },
}

pub(crate) struct PatternSelect {
    list: Entity<FileList>,
    select: bool,
    input: Entity<TextInput>,
    /// Shown items matching the current text (`None`: no pattern typed).
    matches: Option<usize>,
}

impl EventEmitter<PatternEvent> for PatternSelect {}

impl Focusable for PatternSelect {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }
}

impl PatternSelect {
    /// `last` is the pattern used last in this window (preselected, so Enter repeats it); the dialog starts with
    /// "Select".
    pub(crate) fn new(list: Entity<FileList>, last: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            let mut input = TextInput::new(window, cx).with_placeholder("*.jpg; *.png");
            input.set_text(last, cx);
            input.select_all(cx);
            input
        });
        cx.subscribe(&input, |this, _, e: &InputEvent, cx| match e {
            InputEvent::Changed => this.count(cx),
            InputEvent::Submit => this.apply(cx),
            InputEvent::Cancel => cx.emit(PatternEvent::Cancel),
            _ => {}
        })
        .detach();
        let mut this = Self { list, select: true, input, matches: None };
        this.count(cx);
        this
    }

    fn count(&mut self, cx: &mut Context<Self>) {
        self.matches = NamePatterns::new(self.input.read(cx).text()).map(|p| self.list.read(cx).count_pattern(&p));
        cx.notify();
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        if self.matches.is_some_and(|n| n > 0) {
            let pattern = self.input.read(cx).text().trim().to_owned();
            cx.emit(PatternEvent::Apply { pattern, select: self.select });
        }
    }

    fn status(&self) -> String {
        match self.matches {
            None => t("select.separate_several_patterns_stands").into(),
            Some(0) => t("select.no_item_folder_matches").into(),
            Some(n) => filemar_i18n::tn!("select.items_match", n),
        }
    }
}

impl Render for PatternSelect {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
        let action = if self.select { t("select.select") } else { t("select.deselect") };
        let label = match self.matches {
            Some(n) if n > 0 => format!("{action} ({n})"),
            _ => action.to_owned(),
        };
        let ok = if self.matches.is_some_and(|n| n > 0) {
            widgets::primary_button("pattern_ok", label, p).on_click(cx.listener(|this, _, _, cx| this.apply(cx)))
        } else {
            controls::disabled_button("pattern_ok", label, p)
        };
        let cancel = widgets::button("pattern_cancel", t("common.cancel"), p)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(PatternEvent::Cancel)));
        let this = cx.entity().downgrade();
        let mode = controls::radio_group(
            "pattern_mode",
            self.select,
            &[(true, t("select.select")), (false, t("select.deselect"))],
            p,
            move |select, _, cx| {
                let _ = this.update(cx, |d, cx| {
                    d.select = select;
                    cx.notify();
                });
            },
        );
        let status_color = if self.matches == Some(0) { Tone::Error.color(p) } else { p.text_secondary };
        modal::dialog_frame(m::CONFIRM_WIDTH, p)
            .id("pattern_select")
            .on_key_down(cx.listener(|_, e: &KeyDownEvent, _, cx| {
                if Key::of(&e.keystroke) == Some(Key::Escape) {
                    cx.stop_propagation();
                    cx.emit(PatternEvent::Cancel);
                }
            }))
            .child(controls::heading(t("select.select_pattern"), m::FONT_HEADING))
            .child(div().mt(px(12.0)).mb(px(4.0)).child(t("select.names_matching")))
            .child(widgets::text_field(&self.input, p, window, cx))
            .child(div().mt(px(6.0)).text_size(px(m::FONT_SMALL)).text_color(status_color).child(self.status()))
            .child(div().mt(px(10.0)).child(mode))
            .child(modal::button_row([ok.into_any_element(), cancel.into_any_element()]))
    }
}

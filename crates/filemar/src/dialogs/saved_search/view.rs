//! The look of the saved search dialog: a form with the labels in a column on the left, the
//! name's problem right below its field, the reason Save is disabled beside the buttons.

use super::choices::DateMode;
use super::dialog::{SavedSearchDialog, SavedSearchEvent};
use crate::app_state::settings_store::SettingsStore;
use crate::dialogs::DialogMode;
use crate::widgets::dropdown::{choice_entries, dropdown};
use crate::widgets::{self, TextInput, controls, modal};
use filemar_core::keys::Key;
use filemar_fs::listing::Kind;
use filemar_fs::search::{Period, SizeUnit};
use filemar_i18n::t;
use filemar_i18n::tr_mark;
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::theme::Tone;
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, Context, Div, Entity, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

/// A form row: the label in its column, then the controls.
fn row(label: &'static str, content: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .mt(px(8.0))
        .child(controls::label_column(if label.is_empty() { "" } else { t(label) }, m::SAVED_SEARCH_LABEL))
        .child(div().flex_1().min_w_0().flex().items_center().gap(px(8.0)).child(content))
}

fn period_label(period: Period) -> &'static str {
    t(match period {
        Period::Days => tr_mark!("saved_search.days"),
        Period::Weeks => tr_mark!("saved_search.weeks"),
        Period::Months => tr_mark!("saved_search.months"),
        Period::Years => tr_mark!("saved_search.years"),
    })
}

fn date_mode_label(mode: DateMode) -> &'static str {
    t(match mode {
        DateMode::Any => tr_mark!("saved_search.any_time"),
        DateMode::Within => tr_mark!("saved_search.within"),
        DateMode::OlderThan => tr_mark!("saved_search.older_than"),
        DateMode::Between => tr_mark!("saved_search.between"),
    })
}

fn field(input: &Entity<TextInput>, width: f32, p: &Palette, window: &Window, cx: &Context<SavedSearchDialog>) -> Div {
    div().flex_none().w(px(width)).child(widgets::text_field(input, p, window, cx))
}

/// The unit drop-down of a size field (`max`: the upper limit's).
fn unit_menu(dialog: &SavedSearchDialog, max: bool, p: &Palette, cx: &mut Context<SavedSearchDialog>) -> AnyElement {
    let choices = dialog.choices();
    let current = if max { choices.max_unit } else { choices.min_unit };
    let options: Vec<(SizeUnit, SharedString)> = SizeUnit::ALL.iter().map(|u| (*u, u.symbol().into())).collect();
    let weak = cx.weak_entity();
    dropdown(
        &dialog.menus().view(),
        if max { "max_unit" } else { "min_unit" },
        current.symbol(),
        m::SAVED_SEARCH_UNIT,
        p,
        SavedSearchDialog::menus_mut,
        move |_| {
            let weak = weak.clone();
            choice_entries(&options, current, move |unit, _, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.choose(
                        |c| {
                            if max {
                                c.max_unit = unit;
                            } else {
                                c.min_unit = unit;
                            }
                        },
                        cx,
                    );
                });
            })
        },
        cx,
    )
}

/// The date range: its kind, then the count and unit or the two dates.
fn date_controls(dialog: &SavedSearchDialog, p: &Palette, window: &Window, cx: &mut Context<SavedSearchDialog>) -> Div {
    let (choices, inputs) = (dialog.choices(), dialog.inputs());
    let modes = [DateMode::Any, DateMode::Within, DateMode::OlderThan, DateMode::Between];
    let options: Vec<(DateMode, SharedString)> = modes.iter().map(|d| (*d, date_mode_label(*d).into())).collect();
    let (current, weak) = (choices.date_mode, cx.weak_entity());
    let mode = dropdown(
        &dialog.menus().view(),
        "date_mode",
        date_mode_label(current),
        m::SAVED_SEARCH_DATE_MODE,
        p,
        SavedSearchDialog::menus_mut,
        move |_| {
            let weak = weak.clone();
            choice_entries(&options, current, move |mode, _, cx| {
                let _ = weak.update(cx, |this, cx| this.choose(|c| c.date_mode = mode, cx));
            })
        },
        cx,
    );
    let out = div().flex().items_center().gap(px(8.0)).child(mode);
    match choices.date_mode {
        DateMode::Any => out,
        DateMode::Within | DateMode::OlderThan => {
            let options: Vec<(Period, SharedString)> =
                Period::ALL.iter().map(|u| (*u, period_label(*u).into())).collect();
            let (period, weak) = (choices.period, cx.weak_entity());
            let unit = dropdown(
                &dialog.menus().view(),
                "period",
                period_label(period),
                m::SAVED_SEARCH_UNIT + 16.0,
                p,
                SavedSearchDialog::menus_mut,
                move |_| {
                    let weak = weak.clone();
                    choice_entries(&options, period, move |unit, _, cx| {
                        let _ = weak.update(cx, |this, cx| this.choose(|c| c.period = unit, cx));
                    })
                },
                cx,
            );
            out.child(inputs.count.clone()).child(unit)
        }
        DateMode::Between => out
            .child(field(&inputs.from, m::SAVED_SEARCH_DATE, p, window, cx))
            .child(t("saved_search.and"))
            .child(field(&inputs.to, m::SAVED_SEARCH_DATE, p, window, cx)),
    }
}

impl Render for SavedSearchDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
        let problem = self.problem(cx);
        let save_text = match self.mode() {
            DialogMode::New => t("saved_search.save"),
            DialogMode::Edit => t("common.save"),
        };
        let save = match problem {
            None => {
                widgets::primary_button("ss_save", save_text, p).on_click(cx.listener(|this, _, _, cx| this.save(cx)))
            }
            Some(_) => controls::disabled_button("ss_save", save_text, p),
        };
        let cancel = widgets::button("ss_cancel", t("common.cancel"), p)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(SavedSearchEvent::Cancel)));
        let browse = widgets::button("ss_browse", t("cloud.browse"), p)
            .on_click(cx.listener(|this, _, window, cx| this.browse(window, cx)));
        let (choices, inputs) = (self.choices(), self.inputs());
        let subfolders = widgets::checkbox("ss_subfolders", choices.subfolders, t("common.subfolders"), p)
            .on_click(cx.listener(|this, _, _, cx| this.choose(|c| c.subfolders = !c.subfolders, cx)));
        let hidden = widgets::checkbox("ss_hidden", choices.hidden, t("cmd.hidden_items"), p)
            .on_click(cx.listener(|this, _, _, cx| this.choose(|c| c.hidden = !c.hidden, cx)));
        let kinds = [
            (Kind::Any, t("saved_search.kind_any")),
            (Kind::Files, t("find.files_only")),
            (Kind::Folders, t("find.folders_only")),
        ];
        let kind = controls::radio_group("ss_kind", choices.kind, &kinds, p, {
            let weak = cx.weak_entity();
            move |kind, _, cx| {
                let _ = weak.update(cx, |this, cx| this.choose(|c| c.kind = kind, cx));
            }
        });
        let suggestion = self.suggested_name(cx);
        inputs.name.update(cx, |i, _| i.set_placeholder(suggestion));
        let name_problem = self.name_problem(cx).map(|id| {
            div()
                .ml(px(m::SAVED_SEARCH_LABEL))
                .mt(px(4.0))
                .text_size(px(m::FONT_SMALL))
                .text_color(Tone::Error.color(p))
                .child(t(id))
        });
        // The reason Save is disabled; the name's own problem stands below its field already.
        let status = problem
            .filter(|_| name_problem.is_none())
            .map(|id| div().flex_1().text_size(px(m::FONT_SMALL)).text_color(p.text_secondary).child(t(id)));
        let sizes = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(t("saved_search.at_least"))
            .child(field(&inputs.min_size, m::SAVED_SEARCH_NUMBER, p, window, cx))
            .child(unit_menu(self, false, p, cx))
            .child(t("saved_search.at_most"))
            .child(field(&inputs.max_size, m::SAVED_SEARCH_NUMBER, p, window, cx))
            .child(unit_menu(self, true, p, cx));
        let title = match self.mode() {
            DialogMode::New => t("saved_search.new_title"),
            DialogMode::Edit => t("saved_search.edit_title"),
        };
        let date = date_controls(self, p, window, cx);
        modal::dialog_frame(m::SAVED_SEARCH_WIDTH, p)
            .id("saved_search")
            .on_key_down(cx.listener(|_, e: &KeyDownEvent, _, cx| {
                if Key::of(&e.keystroke) == Some(Key::Escape) {
                    cx.stop_propagation();
                    cx.emit(SavedSearchEvent::Cancel);
                }
            }))
            .child(controls::heading(title, m::FONT_HEADING))
            .child(
                row(
                    tr_mark!("saved_search.folder"),
                    div().flex_1().child(widgets::text_field(&inputs.folder, p, window, cx)),
                )
                .child(browse),
            )
            .child(row("", div().flex().gap(px(16.0)).child(subfolders).child(hidden)))
            .child(row(tr_mark!("common.name"), div().flex_1().child(widgets::text_field(&inputs.name, p, window, cx))))
            .children(name_problem)
            .child(row(
                tr_mark!("saved_search.name_contains"),
                div().flex_1().child(widgets::text_field(&inputs.name_pattern, p, window, cx)),
            ))
            .child(row(
                tr_mark!("saved_search.file_types"),
                div().flex_1().child(widgets::text_field(&inputs.extensions, p, window, cx)),
            ))
            .child(row(
                tr_mark!("saved_search.content"),
                div().flex_1().child(widgets::text_field(&inputs.content, p, window, cx)),
            ))
            .child(row(tr_mark!("saved_search.kind"), kind))
            .child(row(tr_mark!("saved_search.size"), sizes))
            .child(row(tr_mark!("saved_search.modified"), date))
            .child(
                div()
                    .flex()
                    .items_center()
                    .mt(px(12.0))
                    .gap(px(8.0))
                    .children(status)
                    .child(modal::button_row([save.into_any_element(), cancel.into_any_element()])),
            )
    }
}

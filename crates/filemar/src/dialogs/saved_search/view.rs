//! The look of the saved search dialog: a form with the labels in a column on the left, the fields as wide as the
//! dialog lets them; beside the folder the browse button and the switches for subfolders and hidden items, beside the
//! name patterns the kinds of items as icons. The name's problem stands right below its field, the reason Save is
//! disabled beside the buttons.

use super::choices::DateMode;
use super::dialog::{SavedSearchDialog, SavedSearchMenu};
use super::icons::{self, FolderSwitch};
use crate::app_state::settings_store::SettingsStore;
use crate::dialogs::DialogMode;
use crate::widgets::dropdown::{choice_entries, dropdown, value_entries};
use crate::widgets::{self, TextInput, Tooltip, controls, dialog_size, drag, modal};
use filemar_core::keys::Key;
use filemar_fs::search::SizeUnit;
use filemar_i18n::{Choice as _, t, tr_mark};
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::theme::Tone;
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, Context, Div, Entity, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _,
    px,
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

fn field(input: &Entity<TextInput>, width: f32, p: &Palette, window: &Window, cx: &Context<SavedSearchDialog>) -> Div {
    div().flex_none().w(px(width)).child(widgets::text_field(input, p, window, cx))
}

/// The unit drop-down of a size field (`max`: the upper limit's).
fn unit_menu(dialog: &SavedSearchDialog, max: bool, p: &Palette, cx: &mut Context<SavedSearchDialog>) -> AnyElement {
    let choices = dialog.choices();
    let current = if max { choices.max_unit } else { choices.min_unit };
    let weak = cx.weak_entity();
    dropdown(
        &dialog.menus().view(),
        if max { SavedSearchMenu::MaxUnit } else { SavedSearchMenu::MinUnit },
        current.symbol(),
        m::SAVED_SEARCH_UNIT,
        p,
        SavedSearchDialog::menus_mut,
        move |_| {
            let weak = weak.clone();
            value_entries(
                SizeUnit::ALL,
                |u| u.symbol().into(),
                &current,
                move |unit, _, cx| {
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
                },
            )
        },
        cx,
    )
}

/// The date range: its kind, then the count and unit or the two dates.
fn date_controls(dialog: &SavedSearchDialog, p: &Palette, window: &Window, cx: &mut Context<SavedSearchDialog>) -> Div {
    let (choices, inputs) = (dialog.choices(), dialog.inputs());
    let (current, weak) = (choices.date_mode, cx.weak_entity());
    let mode = dropdown(
        &dialog.menus().view(),
        SavedSearchMenu::DateMode,
        t(current.label()),
        m::SAVED_SEARCH_DATE_MODE,
        p,
        SavedSearchDialog::menus_mut,
        move |_| {
            let weak = weak.clone();
            choice_entries(current, move |mode, _, cx| {
                let _ = weak.update(cx, |this, cx| this.choose(|c| c.date_mode = mode, cx));
            })
        },
        cx,
    );
    let out = div().flex().items_center().gap(px(8.0)).child(mode);
    match choices.date_mode {
        DateMode::Any => out,
        DateMode::Within | DateMode::OlderThan => {
            let (period, weak) = (choices.period, cx.weak_entity());
            let unit = dropdown(
                &dialog.menus().view(),
                SavedSearchMenu::Period,
                t(period.label()),
                m::SAVED_SEARCH_UNIT + 16.0,
                p,
                SavedSearchDialog::menus_mut,
                move |_| {
                    let weak = weak.clone();
                    choice_entries(period, move |unit, _, cx| {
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
        let problem = self.entered(cx).err();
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
        let cancel =
            widgets::button("ss_cancel", t("common.cancel"), p).on_click(cx.listener(|this, _, _, cx| this.cancel(cx)));
        let browse = controls::icon_button("ss_browse", icons::browse, p)
            .tooltip(Tooltip::text(t("cloud.browse")))
            .on_click(cx.listener(|this, _, window, cx| this.browse(window, cx)));
        let (choices, inputs) = (self.choices(), self.inputs());
        let switch = |s: FolderSwitch, on: bool, tip: &str| {
            controls::icon_toggle(("ss-switch", s as usize), on, move |c| icons::folder_switch(s, on, c), p)
                .tooltip(Tooltip::text(tip.to_owned()))
        };
        let subfolders = switch(FolderSwitch::Subfolders, choices.subfolders, t("common.subfolders"))
            .on_click(cx.listener(|this, _, _, cx| this.choose(|c| c.subfolders = !c.subfolders, cx)));
        let hidden = switch(FolderSwitch::Hidden, choices.hidden, t("cmd.hidden_items"))
            .on_click(cx.listener(|this, _, _, cx| this.choose(|c| c.hidden = !c.hidden, cx)));
        let kind = controls::icon_choices("ss-kind", choices.kind, p, icons::kind, {
            let weak = cx.weak_entity();
            move |kind, _, cx| {
                let _ = weak.update(cx, |this, cx| this.choose(|c| c.kind = kind, cx));
            }
        });
        let suggestion = self.suggested_name(cx);
        inputs.name.update(cx, |i, _| i.set_placeholder(suggestion));
        let name_problem = self.name_problem(cx).map(|problem| {
            div()
                .ml(px(m::SAVED_SEARCH_LABEL))
                .mt(px(4.0))
                .text_size(px(m::FONT_SMALL))
                .text_color(Tone::Error.color(p))
                .child(problem.to_string())
        });
        // The reason Save is disabled; the name's own problem stands below its field already.
        let status = problem.filter(|_| name_problem.is_none()).map(|problem| {
            div().flex_1().text_size(px(m::FONT_SMALL)).text_color(p.text_secondary).child(problem.to_string())
        });
        // The number fields share the room the row leaves; the units keep their width.
        let number = |input, cx: &Context<Self>| {
            div().flex_1().min_w(px(m::SAVED_SEARCH_NUMBER)).child(widgets::text_field(input, p, window, cx))
        };
        let (min_size, max_size) = (number(&inputs.min_size, cx), number(&inputs.max_size, cx));
        let (min_unit, max_unit) = (unit_menu(self, false, p, cx), unit_menu(self, true, p, cx));
        let sizes = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(8.0))
            .child(min_size)
            .child(min_unit)
            .child(div().flex_none().child(t("saved_search.size_to")))
            .child(max_size)
            .child(max_unit);
        let title = match self.mode() {
            DialogMode::New => t("saved_search.new_title"),
            DialogMode::Edit => t("saved_search.edit_title"),
        };
        let date = date_controls(self, p, window, cx);
        let size = self.dialog_size();
        let heading = controls::heading(title, m::FONT_HEADING, p).id("ss-title").on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, e: &MouseDownEvent, window, cx| {
                if e.click_count == 2 {
                    this.toggle_maximized(cx);
                } else {
                    modal::grab(window, cx);
                }
            }),
        );
        size.frame(window.viewport_size(), p, cx)
            .id("saved_search")
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                if Key::of(&e.keystroke) == Some(Key::Escape) {
                    cx.stop_propagation();
                    this.cancel(cx);
                }
            }))
            .child(heading)
            .child(
                row(
                    tr_mark!("saved_search.folder"),
                    div().flex_1().child(widgets::text_field(&inputs.folder, p, window, cx)),
                )
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(2.0))
                        .ml(px(8.0))
                        .child(browse)
                        .child(subfolders)
                        .child(hidden),
                ),
            )
            .child(row(tr_mark!("common.name"), div().flex_1().child(widgets::text_field(&inputs.name, p, window, cx))))
            .children(name_problem)
            .child(
                row(
                    tr_mark!("saved_search.name_contains"),
                    div().flex_1().child(widgets::text_field(&inputs.name_pattern, p, window, cx)),
                )
                .child(kind.ml(px(8.0))),
            )
            .child(row(
                tr_mark!("saved_search.file_types"),
                div().flex_1().child(widgets::text_field(&inputs.extensions, p, window, cx)),
            ))
            .child(row(
                tr_mark!("saved_search.content"),
                div().flex_1().child(widgets::text_field(&inputs.content, p, window, cx)),
            ))
            .child(row(tr_mark!("saved_search.size"), sizes))
            .child(row(tr_mark!("saved_search.modified"), date))
            .child(
                div()
                    .flex()
                    .items_center()
                    .mt(px(12.0))
                    .gap(px(8.0))
                    .children(status)
                    .child(modal::button_row([save.into_any_element(), cancel.into_any_element()], p)),
            )
            .child(dialog_size::maximize_button("ss-maximize", size, p, cx, SavedSearchDialog::toggle_maximized))
            .when(!size.maximized(), |f| {
                f.child(dialog_size::grip("ss-grip", size, p, cx, SavedSearchDialog::start_resize))
            })
            .when(self.resizing(), |f| {
                f.child(drag::tracker(cx, SavedSearchDialog::resize_to, SavedSearchDialog::end_resize))
            })
    }
}

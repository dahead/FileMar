//! Drawing of the batch rename dialog: the option fields, the preview table (only the visible rows are built) and
//! the summary with the buttons. The primary button names the action ("Rename 12 items") and is disabled with the
//! reason while nothing changes.

use super::batch_rename::{BatchRename, RenameOutcome};
use crate::commands::key::Key;
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m};
use crate::widgets::controls::{self, chip_group, error_color, label_column, warn_color};
use crate::widgets::{Tooltip, button, checkbox, modal, primary_button, text_field};
use filemar_core::i18n::t;
use filemar_core::rename::{CaseChange, Scope};
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px, uniform_list,
};
use std::ops::Range;

const LABEL_WIDTH: f32 = 100.0;

impl Render for BatchRename {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = crate::theme::palette(Shared::get(cx).settings.theme, window);
        let frame = modal::dialog_frame(m::RENAME_DIALOG_WIDTH, p)
            .id("batch-rename")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| match Key::of(&e.keystroke) {
                Some(Key::Escape) if !this.running => {
                    cx.stop_propagation();
                    cx.emit(RenameOutcome::Cancelled);
                }
                Some(Key::Enter) if !crate::widgets::focus::on_button(window) => {
                    cx.stop_propagation();
                    this.start(cx);
                }
                _ => {}
            }));
        if self.running {
            return frame.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(controls::busy_indicator(120.0, p))
                    .child(t("rename.renaming")),
            );
        }
        frame
            .child(
                controls::heading(filemar_core::tf!("rename.title", self.sources.len()), m::FONT_HEADING).mb(px(10.0)),
            )
            .child(self.fields(p, window, cx))
            .child(self.preview_table(p, cx))
            .child(self.footer(p, cx))
    }
}

impl BatchRename {
    fn fields(&mut self, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let line =
            |label: &str| div().flex().items_center().gap(px(12.0)).child(label_column(label.to_owned(), LABEL_WIDTH));
        let o = self.options.clone();
        let entity = cx.entity();
        let set = move |f: fn(&mut filemar_core::rename::RenameOptions, bool), value: bool| {
            let entity = entity.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| {
                entity.update(cx, |d, cx| d.change(|o| f(o, value), cx));
            }
        };
        let regex = checkbox("regex", o.use_regex, t("rename.regular_expression"), p)
            .tooltip(Tooltip::text(t("rename.replace_groups_hint")))
            .on_click(set(|o, v| o.use_regex = v, !o.use_regex));
        let case = checkbox("case", o.match_case, t("rename.match_case"), p)
            .on_click(set(|o, v| o.match_case = v, !o.match_case));
        let all = checkbox("all", o.replace_all, t("rename.replace_all_matches"), p)
            .on_click(set(|o, v| o.replace_all = v, !o.replace_all));
        let entity = cx.entity();
        let scope = chip_group(
            "scope",
            o.scope,
            &[
                (Scope::NameOnly, t("common.name")),
                (Scope::ExtensionOnly, t("common.extension")),
                (Scope::NameAndExtension, t("rename.name_extension")),
            ],
            p,
            move |v, _, cx| entity.update(cx, |d, cx| d.change(|o| o.scope = v, cx)),
        );
        let entity = cx.entity();
        let cases = chip_group(
            "casechange",
            o.case,
            &[
                (CaseChange::Unchanged, t("rename.unchanged")),
                (CaseChange::Lower, t("rename.lowercase")),
                (CaseChange::Upper, t("rename.uppercase")),
                (CaseChange::Title, t("rename.title_case")),
            ],
            p,
            move |v, _, cx| entity.update(cx, |d, cx| d.change(|o| o.case = v, cx)),
        );
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                line(t("rename.find"))
                    .child(text_field(&self.search, p, window, cx).w(px(220.0)))
                    .child(t("rename.replace_with"))
                    .child(text_field(&self.replace, p, window, cx).flex_1()),
            )
            .child(line("").child(regex).child(case).child(all))
            .child(line(t("rename.apply_to")).child(scope))
            .child(line(t("rename.new_name")).child(text_field(&self.pattern, p, window, cx).w(px(220.0))).child(
                div().text_size(px(m::FONT_MONO)).text_color(p.text_tertiary).child("{name} {n} {date} {today}"),
            ))
            .child(
                line(t("rename.counter"))
                    .child(t("rename.start_at"))
                    .child(self.start.clone())
                    .child(t("rename.digits"))
                    .child(self.digits.clone()),
            )
            .child(line(t("rename.case")).child(cases))
    }

    fn preview_table(&self, p: &Palette, cx: &mut Context<Self>) -> Div {
        let head = |text: &str| {
            div().flex_1().text_size(px(m::FONT_SMALL)).text_color(p.text_secondary).child(text.to_owned())
        };
        let rows = self.previews.len();
        let height = (rows.max(1) as f32 * m::LIST_ITEM_HEIGHT).min(280.0);
        div()
            .flex()
            .flex_col()
            .mt(px(10.0))
            .p(px(6.0))
            .rounded(px(m::RADIUS_CONTROL as f32))
            .bg(p.content)
            .child(
                div()
                    .flex()
                    .gap(px(12.0))
                    .h(px(18.0))
                    .child(head(t("rename.current_name")))
                    .child(head(t("rename.new_name"))),
            )
            .child(
                uniform_list(
                    "rename-preview",
                    rows,
                    cx.processor(|this, range: Range<usize>, window, cx| {
                        let p = crate::theme::palette(Shared::get(cx).settings.theme, window);
                        this.preview_rows(range, p)
                    }),
                )
                .h(px(height)),
            )
    }

    fn preview_rows(&self, range: Range<usize>, p: &Palette) -> Vec<AnyElement> {
        let cell = || div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis();
        self.previews[range]
            .iter()
            .map(|r| {
                let (text, color) = match r.problem {
                    Some(problem) => (format!("{}  –  {}", r.new, problem.message()), error_color(p)),
                    None if r.new == r.old => (r.new.clone(), p.text_tertiary),
                    None => (r.new.clone(), p.text),
                };
                div()
                    .flex()
                    .w_full()
                    .items_center()
                    .gap(px(12.0))
                    .h(px(m::LIST_ITEM_HEIGHT))
                    .child(cell().child(r.old.clone()))
                    .child(cell().text_color(color).child(text))
                    .into_any_element()
            })
            .collect()
    }

    fn footer(&self, p: &Palette, cx: &mut Context<Self>) -> Div {
        let changes = self.changes();
        let problems = self.previews.iter().filter(|r| r.problem.is_some()).count();
        let mut summary = filemar_core::tf!("rename.will_renamed", changes, self.sources.len());
        if problems > 0 {
            summary.push_str(&filemar_core::tf!("rename.problems_skipped", problems));
        }
        let label = filemar_core::tn!("rename.button", changes);
        let rename = if changes > 0 {
            primary_button("rename", label, p).on_click(cx.listener(|this, _, _, cx| this.start(cx))).into_any_element()
        } else {
            crate::widgets::controls::disabled_button("rename", label, p)
                .font_weight(FontWeight::MEDIUM)
                .tooltip(Tooltip::text(t("rename.no_name_changes_yet")))
                .into_any_element()
        };
        let cancel = button("cancel", t("common.cancel"), p)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(RenameOutcome::Cancelled)));
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .mt(px(16.0))
            .child(
                div().flex_1().text_color(if problems > 0 { warn_color(p) } else { p.text_secondary }).child(summary),
            )
            .child(rename)
            .child(cancel.into_any_element())
            .when(changes == 0, |d| d)
    }
}

//! Drawing of the batch rename dialog: the option fields, the preview table (only the visible rows are built, with
//! what changes highlighted and the full path as tooltip) and the summary with the buttons. The dialog has the size
//! the user gave it at the grip, or the whole window when maximized. The primary button names the action ("Rename
//! 12 items") and is disabled with the reason while nothing changes.

use super::dialog::{BatchRename, first_rule};
use crate::app_state::settings_store::SettingsStore;
use crate::glyphs::{Glyph, glyph};
use crate::widgets::controls::{self, chip_group, label_column};
use crate::widgets::{Tooltip, button, checkbox, drag, modal, primary_button, text_field};
use filemar_core::keys::Key;
use filemar_fs::rename::{Replacement, SearchMode};
use filemar_i18n::t;
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::theme::Tone;
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    AnyElement, Context, CursorStyle, Div, FontWeight, HighlightStyle, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, ParentElement as _, Render, Rgba, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledText, Window, div, prelude::FluentBuilder as _, px,
    uniform_list,
};
use std::ops::Range;

const LABEL_WIDTH: f32 = 100.0;

impl Render for BatchRename {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
        let shown = self.layout().shown(window.viewport_size());
        let frame = modal::dialog_frame(shown.width, p)
            .relative()
            .h(px(shown.height))
            .id("batch-rename")
            .track_focus(self.focus())
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| match Key::of(&e.keystroke) {
                Some(Key::Escape) if !this.running() => {
                    cx.stop_propagation();
                    this.cancel(cx);
                }
                Some(Key::Enter) if !crate::widgets::focus::on_button(window) => {
                    cx.stop_propagation();
                    this.start(cx);
                }
                _ => {}
            }));
        if self.running() {
            return frame.child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap(px(12.0))
                    .child(controls::busy_indicator(120.0, p))
                    .child(t("rename.renaming")),
            );
        }
        let title = controls::heading(filemar_i18n::tf!("rename.title", self.plan().count()), m::FONT_HEADING)
            .id("rename-title")
            .mb(px(10.0))
            .mr(px(2.0 * m::DIALOG_CLOSE_BUTTON + 8.0))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, _, cx| {
                    if e.click_count == 2 {
                        this.toggle_maximized(cx);
                    }
                }),
            );
        frame
            .child(title)
            .child(fields(self, p, window, cx))
            .child(preview_table(self, p, cx))
            .child(footer(self, p, cx))
            .child(maximize_button(self.layout().maximized(), p, cx))
            .when(!self.layout().maximized(), |f| f.child(grip(shown, p, cx)))
            .when(self.resizing(), |f| {
                f.child(drag::tracker(cx, |this, at, _, cx| this.resize_to(at, cx), |this, _, cx| this.end_resize(cx)))
            })
    }
}

/// The button left of the X: maximizes the dialog to the window, or gives it its own size back.
fn maximize_button(maximized: bool, p: &Palette, cx: &mut Context<BatchRename>) -> impl IntoElement {
    let size = m::DIALOG_CLOSE_BUTTON;
    let (hover, pressed) = (mix(p.popup, p.text, 0.08), mix(p.popup, p.text, 0.14));
    let (g, tip) =
        if maximized { (Glyph::Restore, t("window.restore_down")) } else { (Glyph::Maximize, t("window.maximize")) };
    div()
        .id("rename-maximize")
        .absolute()
        .top(px(m::DIALOG_CLOSE_INSET))
        .right(px(m::DIALOG_CLOSE_INSET + size + 4.0))
        .size(px(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(m::RADIUS_CONTROL as f32))
        .hover(move |s| s.bg(hover))
        .active(move |s| s.bg(pressed))
        .child(glyph(g, size, p.text_secondary))
        .tooltip(Tooltip::text(tip))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(|this, _, _, cx| this.toggle_maximized(cx)))
}

/// The grip in the bottom right corner: dragging it resizes the dialog (it stays centered).
fn grip(shown: gpui::Size<f32>, p: &Palette, cx: &mut Context<BatchRename>) -> impl IntoElement {
    div()
        .id("rename-grip")
        .absolute()
        .right(px(2.0))
        .bottom(px(2.0))
        .size(px(m::RESIZE_GRIP))
        .cursor(CursorStyle::ResizeUpLeftDownRight)
        .tooltip(Tooltip::text(t("rename.resize_dialog")))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.start_resize(e.position, shown);
                cx.notify();
            }),
        )
        .child(glyph(Glyph::Grip, m::RESIZE_GRIP, p.text_secondary))
}

fn fields(dialog: &BatchRename, p: &Palette, window: &mut Window, cx: &mut Context<BatchRename>) -> Div {
    let line =
        |label: &str| div().flex().items_center().gap(px(12.0)).child(label_column(label.to_owned(), LABEL_WIDTH));
    let recipe = dialog.plan().recipe();
    let rule = recipe.replacements.first().cloned().unwrap_or_default();
    let case_change = recipe.case.change;
    let inputs = dialog.inputs();
    let entity = cx.entity();
    let set = move |f: fn(&mut Replacement, bool), value: bool| {
        let entity = entity.clone();
        move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| {
            entity.update(cx, |d, cx| d.change(|r| f(first_rule(r), value), cx));
        }
    };
    let regex = rule.mode == SearchMode::Regex;
    let regex = checkbox("regex", regex, t("rename.regular_expression"), p)
        .tooltip(Tooltip::text(t("rename.replace_groups_hint")))
        .on_click(set(|o, v| o.mode = if v { SearchMode::Regex } else { SearchMode::Text }, !regex));
    let case = checkbox("case", rule.match_case, t("rename.match_case"), p)
        .on_click(set(|o, v| o.match_case = v, !rule.match_case));
    let all = checkbox("all", rule.replace_all, t("rename.replace_all_matches"), p)
        .on_click(set(|o, v| o.replace_all = v, !rule.replace_all));
    let entity = cx.entity();
    let scope = chip_group("scope", rule.scope, p, move |v, _, cx| {
        entity.update(cx, |d, cx| {
            d.change(
                |r| {
                    first_rule(r).scope = v;
                    r.case.scope = v;
                },
                cx,
            )
        })
    });
    let entity = cx.entity();
    let cases = chip_group("casechange", case_change, p, move |v, _, cx| {
        entity.update(cx, |d, cx| d.change(|r| r.case.change = v, cx))
    });
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            line(t("rename.find"))
                .child(text_field(&inputs.search, p, window, cx).w(px(220.0)))
                .child(t("rename.replace_with"))
                .child(text_field(&inputs.replace, p, window, cx).flex_1()),
        )
        .child(line("").child(regex).child(case).child(all))
        .child(line(t("rename.apply_to")).child(scope))
        .child(
            line(t("rename.new_name")).child(text_field(&inputs.pattern, p, window, cx).w(px(220.0))).child(
                div().text_size(px(m::FONT_MONO)).text_color(p.text_tertiary).child("{name} {n} {date} {today}"),
            ),
        )
        .child(
            line(t("rename.counter"))
                .child(t("rename.start_at"))
                .child(inputs.start.clone())
                .child(t("rename.digits"))
                .child(inputs.digits.clone()),
        )
        .child(line(t("rename.case")).child(cases))
}

fn preview_table(dialog: &BatchRename, p: &Palette, cx: &mut Context<BatchRename>) -> Div {
    let head =
        |text: &str| div().flex_1().text_size(px(m::FONT_SMALL)).text_color(p.text_secondary).child(text.to_owned());
    let rows = dialog.plan().previews().len();
    let scroll = dialog.preview_scroll().clone();
    let bar = crate::widgets::scroll::scrollbar(&scroll.0.borrow().base_handle, p);
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(3.0 * m::LIST_ITEM_HEIGHT))
        .mt(px(10.0))
        .p(px(6.0))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .bg(p.content)
        .child(
            div()
                .flex()
                .gap(px(12.0))
                .h(px(18.0))
                .pr(px(12.0))
                .child(head(t("rename.current_name")))
                .child(head(t("rename.new_name"))),
        )
        .child(
            div().relative().flex().flex_col().flex_1().min_h_0().children(bar).child(
                uniform_list(
                    "rename-preview",
                    rows,
                    cx.processor(|this, range: Range<usize>, window, cx| {
                        let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
                        preview_rows(this, range, p)
                    }),
                )
                .track_scroll(&scroll)
                .flex_1()
                .pr(px(12.0)),
            ),
        )
}

/// `text` with `marks` in `color` behind it.
fn marked(text: String, marks: &[Range<usize>], color: Rgba) -> StyledText {
    let style = HighlightStyle { background_color: Some(color.into()), ..Default::default() };
    StyledText::new(text).with_highlights(marks.iter().map(|r| (r.clone(), style)))
}

/// `color` faint enough to lie behind text.
fn behind(color: Rgba) -> Rgba {
    Rgba { a: 0.32, ..color }
}

fn preview_rows(dialog: &mut BatchRename, range: Range<usize>, p: &Palette) -> Vec<AnyElement> {
    let cell = |id: (&'static str, usize), tip: SharedString| {
        div()
            .id(id)
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .tooltip(Tooltip::text(tip))
    };
    let folder = dialog.plan().folder().to_owned();
    let path = |name: &str| SharedString::from(folder.join(name).display().to_string());
    let (removed, added) = (behind(Tone::Warning.color(p)), behind(Tone::Success.color(p)));
    range
        .map(|ix| {
            let diff = dialog.plan_mut().diff(ix).clone();
            let r = &dialog.plan().previews()[ix];
            let old = cell(("old", ix), path(r.old.as_str())).child(marked(r.old.to_string(), &diff.removed, removed));
            let new = match r.problem {
                Some(problem) => {
                    let text = format!("{}  –  {}", r.new, problem.message());
                    let tip = format!("{}\n{}", path(&r.new), problem.message());
                    cell(("new", ix), tip.into()).text_color(Tone::Error.color(p)).child(text)
                }
                None if r.new == r.old.as_str() => {
                    cell(("new", ix), path(&r.new)).text_color(p.text_tertiary).child(r.new.clone())
                }
                None => cell(("new", ix), path(&r.new)).child(marked(r.new.clone(), &diff.added, added)),
            };
            div()
                .flex()
                .w_full()
                .items_center()
                .gap(px(12.0))
                .h(px(m::LIST_ITEM_HEIGHT))
                .child(old)
                .child(new)
                .into_any_element()
        })
        .collect()
}

fn footer(dialog: &BatchRename, p: &Palette, cx: &mut Context<BatchRename>) -> Div {
    let changes = dialog.plan().changes();
    let problems = dialog.plan().problems();
    let mut summary = filemar_i18n::tf!("rename.will_renamed", changes, dialog.plan().count());
    if problems > 0 {
        summary.push_str(&filemar_i18n::tf!("rename.problems_skipped", problems));
    }
    let label = filemar_i18n::tn!("rename.button", changes);
    let rename = if changes > 0 {
        primary_button("rename", label, p).on_click(cx.listener(|this, _, _, cx| this.start(cx))).into_any_element()
    } else {
        crate::widgets::controls::disabled_button("rename", label, p)
            .font_weight(FontWeight::MEDIUM)
            .tooltip(Tooltip::text(t("rename.no_name_changes_yet")))
            .into_any_element()
    };
    let cancel = button("cancel", t("common.cancel"), p).on_click(cx.listener(|this, _, _, cx| this.cancel(cx)));
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .mt(px(16.0))
        .child(
            div()
                .flex_1()
                .text_color(if problems > 0 { Tone::Warning.color(p) } else { p.text_secondary })
                .child(summary),
        )
        .child(rename)
        .child(cancel.into_any_element())
        .when(changes == 0, |d| d)
}

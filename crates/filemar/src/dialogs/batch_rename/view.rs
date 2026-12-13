//! Drawing of the batch rename dialog: the option fields, the preview table (only the visible rows are built, with
//! what changes highlighted and the full path as tooltip) and the summary with the buttons. The dialog has the size
//! the user gave it at the grip, or the whole window when maximized. The primary button names the action ("Rename
//! 12 items") and is disabled with the reason while nothing changes.

use super::columns::{CHECK_WIDTH, ColumnWidths, SizedColumn};
use super::dialog::{BatchRename, RowStep};
use super::icons::{self, CounterPart, RuleSwitch};
use super::inputs::{RuleFields, RuleId};
use super::plan::Coverage;
use super::presets::PresetMenu;
use crate::app_state::settings_store::SettingsStore;
use crate::glyphs::{Glyph, glyph};
use crate::widgets::controls::{self, icon_choices, icon_toggle, label_column, small_button};
use crate::widgets::dropdown::dropdown;
use crate::widgets::{
    CheckState, TextInput, Tooltip, button, check_box, checkbox, drag, modal, primary_button, text_field,
};
use filemar_core::keys::Key;
use filemar_core::rename_presets::PresetNameProblem;
use filemar_fs::rename::{NameOrigin, Replacement, SearchMode};
use filemar_i18n::{t, tf};
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::notice::Severity;
use filemar_ui_base::theme::Tone;
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    AnyElement, AppContext as _, Context, CursorStyle, Div, FontWeight, HighlightStyle, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement as _, Render, Rgba, SharedString,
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
            .flex_1()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, _, cx| {
                    if e.click_count == 2 {
                        this.toggle_maximized(cx);
                    }
                }),
            );
        let header = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .mb(px(10.0))
            .mr(px(2.0 * m::DIALOG_CLOSE_BUTTON + 8.0))
            .child(title)
            .child(preset_menu(self, p, cx));
        frame
            .child(header)
            .children(save_row(self, p, window, cx))
            .children(preset_notice(self, p))
            .child(fields(self, p, window, cx))
            .child(preview_table(self, p, window, cx))
            .child(footer(self, p, cx))
            .child(maximize_button(self.layout().maximized(), p, cx))
            .when(!self.layout().maximized(), |f| f.child(grip(shown, p, cx)))
            .when(self.dragging(), |f| {
                f.child(drag::tracker(cx, |this, at, _, cx| this.drag_to(at, cx), |this, _, cx| this.end_drag(cx)))
            })
    }
}

/// The preset menu: named after the preset loaded last.
fn preset_menu(dialog: &BatchRename, p: &Palette, cx: &mut Context<BatchRename>) -> AnyElement {
    let presets = dialog.presets();
    let label = match &presets.current {
        Some(kind) => kind.label(),
        None => t("rename.presets").to_owned(),
    };
    let (entity, facts) = (cx.entity(), dialog.preset_menu_facts(cx));
    dropdown(
        &presets.menu.view(),
        PresetMenu,
        label,
        240.0,
        p,
        |d: &mut BatchRename| &mut d.presets_mut().menu,
        move |_| facts.entries(&entity),
        cx,
    )
}

/// While saving a preset: its name, Save (Replace when the name is taken) and Cancel.
fn save_row(dialog: &BatchRename, p: &Palette, window: &mut Window, cx: &mut Context<BatchRename>) -> Option<Div> {
    let presets = dialog.presets();
    let save = presets.save_as.as_ref()?;
    let (save_button, problem) = match &save.name {
        Ok(name) => {
            let label = if presets.exists(name) { t("rename.preset_replace") } else { t("common.save") };
            let button =
                primary_button("preset-save", label, p).on_click(cx.listener(|this, _, _, cx| this.save_preset(cx)));
            (button.into_any_element(), None)
        }
        Err(problem) => {
            let reason = match problem {
                PresetNameProblem::Empty => t("rename.preset_name_empty"),
                PresetNameProblem::NotAFileName => t("rename.preset_name_invalid"),
            };
            let button = controls::disabled_button("preset-save", t("common.save"), p).font_weight(FontWeight::MEDIUM);
            (button.into_any_element(), (!matches!(problem, PresetNameProblem::Empty)).then_some(reason))
        }
    };
    let cancel =
        button("preset-cancel", t("common.cancel"), p).on_click(cx.listener(|this, _, _, cx| this.cancel_save(cx)));
    Some(
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .mb(px(8.0))
            .child(label_column(t("rename.preset_name"), LABEL_WIDTH).flex_none())
            .child(text_field(&save.input, p, window, cx).w(px(260.0)))
            .child(save_button)
            .child(cancel.into_any_element())
            .children(problem.map(|text| div().text_color(Tone::Error.color(p)).child(text))),
    )
}

/// What the last preset action did.
fn preset_notice(dialog: &BatchRename, p: &Palette) -> Option<Div> {
    let shown = dialog.presets().notice.as_ref()?.shown();
    let color = match shown.severity {
        Severity::Error => Tone::Error.color(p),
        Severity::Info => p.text_secondary,
    };
    Some(div().mb(px(8.0)).text_size(px(m::FONT_SMALL)).text_color(color).child(shown.text))
}

impl BatchRename {
    /// A key pressed in the preview; true when the preview used it.
    fn table_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let m = e.keystroke.modifiers;
        if m.control || m.alt || m.shift || m.platform {
            return false;
        }
        let key = Key::of(&e.keystroke);
        // While a name is typed the keys are the field's; F2 selects the next part of the name.
        if self.name_edit().is_some() {
            if key == Some(Key::F2) {
                self.next_name_part(cx);
                return true;
            }
            return false;
        }
        let step = match key {
            Some(Key::ArrowUp) => RowStep::Previous,
            Some(Key::ArrowDown) => RowStep::Next,
            Some(Key::Home) => RowStep::First,
            Some(Key::End) => RowStep::Last,
            Some(Key::Space) => {
                if let Some(ix) = self.selected() {
                    self.toggle_item(ix, cx);
                }
                return true;
            }
            Some(Key::F2) => {
                if let Some(ix) = self.selected() {
                    self.begin_edit(ix, window, cx);
                }
                return true;
            }
            _ => return false,
        };
        self.step_selection(step, cx);
        true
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

fn fields(dialog: &BatchRename, p: &'static Palette, window: &mut Window, cx: &mut Context<BatchRename>) -> Div {
    let line = |label: &str| {
        div().flex().items_center().gap(px(12.0)).child(label_column(label.to_owned(), LABEL_WIDTH).flex_none())
    };
    let recipe = dialog.plan().recipe();
    let case = recipe.case;
    let entity = cx.entity();
    let e1 = entity.clone();
    let changes = icon_choices("case-change", case.change, p, icons::case, move |v, _, cx| {
        e1.update(cx, |d, cx| d.change(|r| r.case.change = v, cx))
    });
    let e2 = entity.clone();
    let case_scope = icon_choices("case-scope", case.scope, p, icons::scope, move |v, _, cx| {
        e2.update(cx, |d, cx| d.change(|r| r.case.scope = v, cx))
    });
    let inputs = dialog.inputs();
    let mut rules = div().flex().flex_col().flex_1().min_w_0().gap(px(4.0));
    for (index, (rule, fields)) in recipe.replacements.iter().zip(&inputs.rules).enumerate() {
        rules = rules.child(rule_row(index, rule, fields, p, window, cx));
    }
    let add = small_button("rule-add", "+", true, p)
        .tooltip(Tooltip::text(t("rename.add_rule")))
        .on_click(cx.listener(|this, _, window, cx| this.add_rule(window, cx)));
    let rules = rules.child(div().flex().child(add));
    let pattern = inputs.pattern.clone();
    let tokens =
        div().flex().items_center().gap(px(2.0)).children(["{name}", "{n}", "{date}", "{today}"].map(|token| {
            let pattern = pattern.clone();
            small_button(SharedString::new_static(token), token, true, p)
                .text_color(p.text_secondary)
                .tooltip(Tooltip::text(t("rename.insert_token")))
                .on_click(move |_, window, cx| {
                    pattern.update(cx, |i, cx| {
                        let at = i.selection();
                        i.insert_pasted(at, token, cx);
                    });
                    TextInput::focus(&pattern, window, cx);
                })
        }));
    let number = |id: &'static str, part: CounterPart, tip: &str, field: AnyElement| {
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(6.0))
            .tooltip(Tooltip::text(tip.to_owned()))
            .child(icons::counter(part, p.text_secondary))
            .child(field)
    };
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .items_start()
                .gap(px(12.0))
                .child(label_column(t("rename.replacements"), LABEL_WIDTH).flex_none().mt(px(8.0)))
                .child(rules),
        )
        .child(line(t("rename.new_name")).child(text_field(&inputs.pattern, p, window, cx).w(px(260.0))).child(tokens))
        .child(
            line(t("rename.counter"))
                .child(number(
                    "counter-start",
                    CounterPart::Start,
                    t("rename.start_at"),
                    inputs.start.clone().into_any_element(),
                ))
                .child(number(
                    "counter-digits",
                    CounterPart::Digits,
                    t("rename.digits"),
                    inputs.digits.clone().into_any_element(),
                )),
        )
        .child(line(t("rename.case")).child(changes).child(div().w(px(8.0))).child(case_scope))
}

/// What is dragged when a rule's handle is dragged to a new place.
#[derive(Clone, Copy)]
struct RuleDrag(RuleId);

/// One replacement rule: drag handle, on/off, Find → Replace, its switches, the part of the name and remove.
fn rule_row(
    index: usize,
    rule: &Replacement,
    fields: &RuleFields,
    p: &'static Palette,
    window: &mut Window,
    cx: &mut Context<BatchRename>,
) -> impl IntoElement {
    let id = fields.id;
    let entity = cx.entity();
    let set = move |f: fn(&mut Replacement)| {
        let entity = entity.clone();
        move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| {
            entity.update(cx, |d, cx| d.change_rule(id, f, cx));
        }
    };
    let error = rule.compile().err();
    let search = text_field(&fields.search, p, window, cx)
        .flex_1()
        .min_w(px(120.0))
        .when(error.is_some(), |f| f.border_color(Tone::Error.color(p)));
    let search =
        div().id(("rule-search", id.0)).flex().flex_1().min_w_0().child(search).when_some(error, |d, e| {
            d.tooltip(Tooltip::text(format!("{}\n{e}", t("rename.invalid_regular_expression"))))
        });
    let replace = text_field(&fields.replace, p, window, cx).flex_1().min_w(px(120.0));
    let toggle = |s: RuleSwitch, on: bool, tip: String, f: fn(&mut Replacement)| {
        icon_toggle(SharedString::from(format!("rule-{}-{s:?}", id.0)), on, |c| icons::switch(s, c), p)
            .tooltip(Tooltip::text(tip))
            .on_click(set(f))
    };
    let regex_tip = format!("{}\n{}", t("rename.regular_expression"), t("rename.replace_groups_hint"));
    let regex = rule.mode == SearchMode::Regex;
    let entity = cx.entity();
    let scope = icon_choices(
        SharedString::from(format!("rule-scope-{}", id.0)),
        rule.scope,
        p,
        icons::scope,
        move |v, _, cx| entity.update(cx, |d, cx| d.change_rule(id, |r| r.scope = v, cx)),
    );
    let name: SharedString =
        if rule.search.is_empty() { tf!("rename.rule_n", index + 1).into() } else { rule.search.clone().into() };
    let handle = div()
        .id(("rule-handle", id.0))
        .w(px(14.0))
        .flex_none()
        .text_color(p.text_tertiary)
        .cursor(CursorStyle::OpenHand)
        .tooltip(Tooltip::text(t("rename.drag_rule")))
        .child("≡")
        .on_drag(RuleDrag(id), move |_, _, _, cx| {
            let name = name.clone();
            cx.new(|_| drag::DragLabel { name, p })
        });
    div()
        .id(("rule", id.0))
        .flex()
        .items_center()
        .gap(px(6.0))
        .border_t_2()
        .border_color(gpui::transparent_black())
        .drag_over::<RuleDrag>(move |style, drag, _, _| if drag.0 != id { style.border_color(p.accent) } else { style })
        .on_drop::<RuleDrag>(cx.listener(move |this, drag: &RuleDrag, _, cx| this.move_rule(drag.0, index, cx)))
        .child(handle)
        .child(
            checkbox(("rule-on", id.0), rule.enabled, "", p)
                .tooltip(Tooltip::text(t("rename.rule_enabled")))
                .on_click(set(|r| r.enabled = !r.enabled)),
        )
        .child(search)
        .child(div().flex_none().text_color(p.text_tertiary).child("→"))
        .child(replace)
        .child(toggle(RuleSwitch::Regex, regex, regex_tip, |r| {
            r.mode = match r.mode {
                SearchMode::Text => SearchMode::Regex,
                SearchMode::Regex => SearchMode::Text,
            }
        }))
        .child(toggle(RuleSwitch::MatchCase, rule.match_case, t("rename.match_case").to_owned(), |r| {
            r.match_case = !r.match_case
        }))
        .child(toggle(RuleSwitch::EveryMatch, rule.replace_all, t("rename.replace_all_matches").to_owned(), |r| {
            r.replace_all = !r.replace_all
        }))
        .child(div().w(px(4.0)))
        .child(scope)
        .child(
            small_button(("rule-remove", id.0), "−", true, p)
                .tooltip(Tooltip::text(t("rename.remove_rule")))
                .on_click(cx.listener(move |this, _, _, cx| this.remove_rule(id, cx))),
        )
}

/// The preview: a header with the columns and a row per item, each with its check box; a click selects a row.
fn preview_table(
    dialog: &BatchRename,
    p: &Palette,
    window: &Window,
    cx: &mut Context<BatchRename>,
) -> impl IntoElement {
    let widths = dialog.layout().columns();
    let rows = dialog.plan().previews().len();
    let scroll = dialog.preview_scroll().clone();
    let bar = crate::widgets::scroll::scrollbar(&scroll.0.borrow().base_handle, p);
    let all = match dialog.plan().coverage() {
        Coverage::All => CheckState::On,
        Coverage::Some => CheckState::Partial,
        Coverage::None => CheckState::Off,
    };
    let check_all = div()
        .id("rename-check-all")
        .w(px(CHECK_WIDTH))
        .flex()
        .flex_none()
        .justify_center()
        .tooltip(Tooltip::text(t("rename.include_all")))
        .child(check_box(all, p))
        .on_click(cx.listener(|this, _, _, cx| this.toggle_all(cx)));
    let header = div()
        .flex()
        .items_center()
        .h(px(24.0))
        .pr(px(12.0))
        .border_b_1()
        .border_color(p.divider)
        .child(check_all)
        .child(sized_head(SizedColumn::OldName, widths, p, cx))
        .child(sized_head(SizedColumn::NewName, widths, p, cx))
        .child(head_text(t("rename.status"), p).flex_1().min_w_0().px(px(CELL_PAD)));
    let focused = dialog.table_focus().is_focused(window);
    div()
        .id("rename-table")
        .track_focus(dialog.table_focus())
        .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
            if this.table_key(e, window, cx) {
                cx.stop_propagation();
            }
        }))
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(3.0 * m::LIST_ITEM_HEIGHT))
        .mt(px(10.0))
        .p(px(6.0))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .bg(p.content)
        .border_1()
        .border_color(if focused { p.accent } else { p.content })
        .child(header)
        .child(
            div().relative().flex().flex_col().flex_1().min_h_0().children(bar).child(
                uniform_list(
                    "rename-preview",
                    rows,
                    cx.processor(|this, range: Range<usize>, window, cx| {
                        let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
                        preview_rows(this, range, p, window, cx)
                    }),
                )
                .track_scroll(&scroll)
                .flex_1()
                .pr(px(12.0)),
            ),
        )
}

/// Room between a cell's text and the column borders.
const CELL_PAD: f32 = 6.0;

/// A column title.
fn head_text(text: &str, p: &Palette) -> Div {
    div()
        .text_size(px(m::FONT_SMALL))
        .text_color(p.text_secondary)
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .child(text.to_owned())
}

/// The title of a sized column and its right border, which a drag moves (a double click: default width).
fn sized_head(
    column: SizedColumn,
    widths: ColumnWidths,
    p: &Palette,
    cx: &mut Context<BatchRename>,
) -> impl IntoElement {
    let width = widths.width(column);
    let title = match column {
        SizedColumn::OldName => t("rename.current_name"),
        SizedColumn::NewName => t("rename.new_name"),
    };
    let line = mix(p.divider, p.text, 0.2);
    let border = div()
        .id(("rename-column-border", column.ix()))
        .absolute()
        .top_0()
        .bottom_0()
        .right(px(-4.0))
        .w(px(8.0))
        .flex()
        .justify_center()
        .cursor(CursorStyle::ResizeLeftRight)
        .child(div().w(px(1.0)).h_full().bg(line))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                if e.click_count == 2 {
                    this.reset_column(column, cx);
                } else {
                    this.start_column_drag(column, e.position);
                    cx.notify();
                }
            }),
        );
    div()
        .relative()
        .h_full()
        .flex()
        .items_center()
        .flex_none()
        .w(px(width))
        .px(px(CELL_PAD))
        .child(head_text(title, p))
        .child(border)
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

fn preview_rows(
    dialog: &mut BatchRename,
    range: Range<usize>,
    p: &Palette,
    window: &Window,
    cx: &mut Context<BatchRename>,
) -> Vec<AnyElement> {
    let widths = dialog.layout().columns();
    let cell = |id: (&'static str, usize), width: Option<f32>, tip: SharedString| {
        div()
            .id(id)
            .px(px(CELL_PAD))
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .map(|d| match width {
                Some(w) => d.flex_none().w(px(w)),
                None => d.flex_1(),
            })
            .tooltip(Tooltip::text(tip))
    };
    let folder = dialog.plan().folder().to_owned();
    let path = |name: &str| SharedString::from(folder.join(name).display().to_string());
    let (removed, added) = (behind(Tone::Warning.color(p)), behind(Tone::Success.color(p)));
    let focused = dialog.table_focus().is_focused(window);
    let selected_bg = if focused { mix(p.content, p.accent, 0.22) } else { mix(p.content, p.text, 0.10) };
    let hover_bg = mix(p.content, p.text, 0.05);
    let old_w = Some(widths.width(SizedColumn::OldName));
    let new_w = Some(widths.width(SizedColumn::NewName));
    let editing = dialog.name_edit().map(|e| (e.index(), e.input().clone()));
    range
        .map(|ix| {
            let diff = dialog.plan_mut().diff(ix).clone();
            let r = &dialog.plan().previews()[ix];
            let left_out = r.origin == NameOrigin::LeftOut;
            let by_hand = r.origin == NameOrigin::ByHand;
            let old = cell(("old", ix), old_w, path(r.old.as_str()))
                .when(left_out, |c| c.text_color(p.text_tertiary))
                .child(marked(r.old.to_string(), &diff.removed, removed));
            let new = cell(("new", ix), new_w, path(&r.new)).when(by_hand, |c| c.italic()).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    if e.click_count == 2 {
                        cx.stop_propagation();
                        this.begin_edit(ix, window, cx);
                    }
                }),
            );
            let (new, status) = match r.problem {
                Some(problem) => (
                    new.text_color(Tone::Error.color(p)).child(r.new.clone()),
                    Some((problem.message(), Tone::Error.color(p))),
                ),
                None if left_out => (
                    new.text_color(p.text_tertiary).child(r.new.clone()),
                    Some((t("rename.left_out"), p.text_tertiary)),
                ),
                None if r.new == r.old.as_str() => (
                    new.text_color(p.text_tertiary).child(r.new.clone()),
                    by_hand.then(|| (t("rename.by_hand"), p.text_secondary)),
                ),
                None => (
                    new.child(marked(r.new.clone(), &diff.added, added)),
                    by_hand.then(|| (t("rename.by_hand"), p.text_secondary)),
                ),
            };
            let new = match &editing {
                Some((at, input)) if *at == ix => name_field(input, new_w, p),
                _ => new.into_any_element(),
            };
            let reset = by_hand.then(|| {
                small_button(("rename-reset", ix), "↺", true, p)
                    .tooltip(Tooltip::text(t("rename.follow_rules_again")))
                    .on_click(cx.listener(move |this, _, _, cx| this.reset_name(ix, cx)))
            });
            let status_text = div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .when_some(status, |c, (text, color)| c.text_color(color).child(text));
            let status = cell(("status", ix), None, status.map(|(text, _)| text).unwrap_or_default().into())
                .flex()
                .items_center()
                .gap(px(4.0))
                .text_size(px(m::FONT_SMALL))
                .child(status_text)
                .children(reset);
            let check = div()
                .id(("rename-check", ix))
                .w(px(CHECK_WIDTH))
                .flex()
                .flex_none()
                .justify_center()
                .child(check_box(if left_out { CheckState::Off } else { CheckState::On }, p))
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_item(ix, cx)));
            div()
                .id(("rename-row", ix))
                .flex()
                .w_full()
                .items_center()
                .h(px(m::LIST_ITEM_HEIGHT))
                .rounded(px(m::RADIUS_CONTROL as f32))
                .map(|d| if dialog.selected() == Some(ix) { d.bg(selected_bg) } else { d.hover(|s| s.bg(hover_bg)) })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        // A click into the open field places its caret.
                        if this.name_edit().is_none_or(|e| e.index() != ix) {
                            this.select(ix, window, cx);
                        }
                    }),
                )
                .child(check)
                .child(old)
                .child(new)
                .child(status)
                .into_any_element()
        })
        .collect()
}

/// The field of a name typed by hand, in the new name's cell.
fn name_field(input: &gpui::Entity<TextInput>, width: Option<f32>, p: &Palette) -> AnyElement {
    div()
        .flex_none()
        .when_some(width, |d, w| d.w(px(w)))
        .px(px(2.0))
        .child(
            div()
                .flex()
                .items_center()
                .h(px(m::LIST_ITEM_HEIGHT - 2.0))
                .px(px(CELL_PAD - 3.0))
                .rounded(px(m::RADIUS_CONTROL as f32))
                .bg(p.content)
                .border_1()
                .border_color(p.accent)
                .overflow_hidden()
                .child(input.clone()),
        )
        .into_any_element()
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

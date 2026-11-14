//! Drawing a plugin's form ([`super::plugin_form`]): labels above their fields, a hint or the field's error below
//! it, the fields in a scroll area with an overlay scroll bar.

use super::plugin_dialog::PluginDialog;
use super::plugin_form::{Control, Field, browse, form};
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::dropdown::{choice_entries, dropdown};
use crate::widgets::{self, controls, scroll};
use filemar_core::i18n::t;
use filemar_plugin_api::abi::{CONTROL_FILE, CONTROL_FOLDER, CONTROL_HEADING, CONTROL_NOTE, CONTROL_PASSWORD};
use gpui::{
    AnyElement, Context, Div, Focusable as _, FontWeight, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

/// The look of a text field that cannot be changed.
fn static_field(text: String, p: &Palette) -> Div {
    div()
        .flex()
        .items_center()
        .h(px(m::CONTROL_HEIGHT))
        .px(px(10.0))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .border_1()
        .border_color(mix(p.divider, p.text, 0.1))
        .text_color(p.text_tertiary)
        .overflow_hidden()
        .whitespace_nowrap()
        .child(text)
}

/// Draws the fields of `this`'s form.
pub fn render(this: &mut PluginDialog, p: &Palette, window: &mut Window, cx: &mut Context<PluginDialog>) -> AnyElement {
    let menus = form(this).menus.view();
    let f = form(this);
    let mut column = div().flex().flex_col();
    let visible: Vec<usize> = f.visible().collect();
    for i in visible {
        let field = &f.fields[i];
        let def = &field.def;
        let label = if def.required { format!("{} *", def.label) } else { def.label.clone() };
        let element: AnyElement = match (&field.control, def.kind) {
            (Control::Label, CONTROL_NOTE) => {
                div().mt(px(10.0)).text_color(p.text_secondary).child(label).into_any_element()
            }
            (Control::Label, CONTROL_HEADING) => {
                div().mt(px(16.0)).font_weight(FontWeight::SEMIBOLD).child(label).into_any_element()
            }
            (Control::Label, _) => {
                let open = f.advanced_open;
                let title = if def.label.is_empty() { t("Advanced").to_owned() } else { def.label.clone() };
                let chevron = if open { "▾" } else { "▸" };
                controls::link(("form_advanced", i), format!("{chevron}  {title}"), p)
                    .mt(px(14.0))
                    .on_click(cx.listener(|this, _, _, cx| {
                        form(this).toggle_advanced(cx);
                        cx.notify();
                    }))
                    .into_any_element()
            }
            (Control::Check(on), _) => {
                let on = *on;
                let check = widgets::checkbox(("form_check", i), on, label, p);
                let check = if def.enabled {
                    check.on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(Field { control: Control::Check(c), .. }) = form(this).fields.get_mut(i) {
                            *c = !on;
                        }
                        this.field_changed(i, cx);
                    }))
                } else {
                    check.passive().opacity(0.5)
                };
                div().mt(px(10.0)).child(check).into_any_element()
            }
            (Control::Choice(current), _) => {
                let current = *current;
                let shown = def.choices.get(current).map(|(_, l)| l.clone()).unwrap_or_default();
                let control = if def.enabled {
                    let options: Vec<(usize, SharedString)> =
                        def.choices.iter().enumerate().map(|(i, (_, l))| (i, l.clone().into())).collect();
                    let entity = cx.entity().downgrade();
                    dropdown(
                        &menus,
                        format!("form-choice-{i}"),
                        shown,
                        m::PLUGIN_FORM_WIDTH - 2.0 * m::DIALOG_PADDING as f32,
                        p,
                        |d: &mut PluginDialog| &mut form(d).menus,
                        move |_| {
                            let entity = entity.clone();
                            choice_entries(&options, current, move |chosen, _, cx| {
                                let _ = entity.update(cx, |this, cx| {
                                    if let Some(Field { control: Control::Choice(c), .. }) =
                                        form(this).fields.get_mut(i)
                                    {
                                        *c = chosen;
                                    }
                                    this.field_changed(i, cx);
                                });
                            })
                        },
                        cx,
                    )
                } else {
                    static_field(shown, p).into_any_element()
                };
                labeled(&label, control)
            }
            (Control::Area(area), _) => {
                let focused = area.focus_handle(cx).is_focused(window);
                let empty = area.read(cx).text().is_empty();
                let placeholder = (empty && !def.placeholder.is_empty()).then(|| def.placeholder.clone());
                let frame = div()
                    .relative()
                    .h(px(m::PLUGIN_FORM_AREA_HEIGHT))
                    .rounded(px(m::RADIUS_CONTROL as f32))
                    .bg(p.content)
                    .border_1()
                    .border_color(mix(p.divider, p.text, 0.15))
                    .overflow_hidden()
                    .when(focused, |d| d.border_b_2().border_color(p.accent))
                    .when(!def.enabled, |d| d.opacity(0.6))
                    .child(area.clone())
                    .when_some(placeholder, |d, text| {
                        d.child(div().absolute().top(px(6.0)).left(px(8.0)).text_color(p.text_tertiary).child(text))
                    });
                labeled(&label, frame.into_any_element())
            }
            (Control::Line(input), kind) => {
                let control = if def.enabled {
                    let mut row = div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(widgets::text_field(input, p, window, cx).flex_1());
                    if kind == CONTROL_PASSWORD {
                        let text = if field.revealed { t("Hide") } else { t("Show") };
                        row = row.child(controls::small_button(("form_reveal", i), text, true, p).on_click(
                            cx.listener(move |this, _, _, cx| {
                                let field = &mut form(this).fields[i];
                                field.revealed = !field.revealed;
                                if let Control::Line(input) = &field.control {
                                    let masked = !field.revealed;
                                    input.update(cx, |input, cx| {
                                        input.masked = masked;
                                        cx.notify();
                                    });
                                }
                                cx.notify();
                            }),
                        ));
                    }
                    if matches!(kind, CONTROL_FILE | CONTROL_FOLDER) {
                        let folder = kind == CONTROL_FOLDER;
                        row = row.child(
                            widgets::button(("form_browse", i), t("Browse …"), p)
                                .on_click(cx.listener(move |_, _, _, cx| browse(i, folder, cx))),
                        );
                    }
                    row.into_any_element()
                } else {
                    let text = input.read(cx).text();
                    let text =
                        if kind == CONTROL_PASSWORD { "•".repeat(text.chars().count()) } else { text.to_owned() };
                    static_field(text, p).into_any_element()
                };
                labeled(&label, control)
            }
        };
        column = column.child(element);
        // The field's error takes the place of its hint.
        match f.shown_error(i, cx) {
            Some(error) => {
                column = column.child(controls::help_text(error, p).mt(px(4.0)).text_color(controls::error_color(p)));
            }
            None if !def.hint.is_empty() => column = column.child(controls::help_text(def.hint.clone(), p).mt(px(4.0))),
            None => {}
        }
    }
    // Room on the right for the overlay scroll bar.
    let fields = scroll::scroll_y("plugin_form_fields", &f.scroll).max_h(px(m::PLUGIN_FORM_MAX_HEIGHT)).pr(px(10.0));
    div()
        .relative()
        .mt(px(4.0))
        .mr(px(-10.0))
        .child(fields.child(column))
        .children(scroll::scrollbar(&f.scroll, p))
        .into_any_element()
}

/// A field with its label above it.
fn labeled(label: &str, control: AnyElement) -> AnyElement {
    div().mt(px(10.0)).child(div().mb(px(4.0)).child(label.to_owned())).child(control).into_any_element()
}

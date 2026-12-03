//! Custom commands page: the user's own programs and scripts for the selection or the current folder (Tools menu,
//! context menu, command palette): "Add command" first, then one row per command that opens its details; deleting
//! can be undone. A short description and the placeholders follow below the list.

use super::dialog::{SettingsDialog, SettingsEvent};
use super::rows::Rows;
use crate::app_state::settings_store::SettingsStore;
use crate::widgets::controls::{help_text, label_column, link, radio_group, small_button};
use crate::widgets::{InputEvent, TextInput, Tooltip, checkbox, primary_button, text_field};
use filemar_core::custom_commands::{CommandTarget, CustomCommand, CustomCommandId};
use filemar_core::settings::Settings;
use filemar_core::step::Step;
use filemar_i18n::t;
use filemar_i18n::tr_mark;
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    AppContext as _, Context, Div, Entity, FontWeight, InteractiveElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

/// Placeholders of the arguments, each with what it stands for (shown as chips with a tooltip).
const PLACEHOLDERS: [(&str, &str); 6] = [
    ("{path}", tr_mark!("prefs.first_selected_item_folder")),
    ("{paths}", tr_mark!("prefs.all_selected_items")),
    ("{name}", tr_mark!("prefs.name_first_selected_item")),
    ("{nameNoExt}", tr_mark!("prefs.name_without_extension")),
    ("{ext}", tr_mark!("common.extension")),
    ("{folder}", tr_mark!("prefs.current_folder")),
];

/// Label, placeholder and the field of [`CustomCommand`] of each text field.
/// The text of one field of a command.
type FieldAccess = fn(&mut CustomCommand) -> &mut String;

const FIELDS: [(&str, &str, FieldAccess); 5] = [
    (tr_mark!("common.name"), tr_mark!("prefs.e_g_open_vs"), |c| &mut c.name),
    (tr_mark!("prefs.program"), tr_mark!("prefs.e_g_code_full"), |c| &mut c.program),
    (tr_mark!("prefs.arguments"), "{paths}", |c| &mut c.arguments),
    (tr_mark!("prefs.working_folder"), tr_mark!("prefs.current_folder"), |c| &mut c.working_dir),
    (tr_mark!("prefs.file_types"), tr_mark!("prefs.e_g_jpg_png"), |c| &mut c.extensions),
];

/// The custom command `id` in `s`.
fn command_mut(s: &mut Settings, id: CustomCommandId) -> Option<&mut CustomCommand> {
    s.tools.custom_commands.iter_mut().find(|c| c.id == id)
}

/// The text fields of command `c` (created when its details open).
fn fields(
    d: &mut SettingsDialog,
    c: &CustomCommand,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) -> Vec<Entity<TextInput>> {
    let id = c.id;
    if let Some(fields) = d.parts().custom.fields_of(id) {
        return fields;
    }
    let mut c = c.clone();
    let (mut fields, mut subs) = (Vec::new(), Vec::new());
    for (k, (_, placeholder, get)) in FIELDS.into_iter().enumerate() {
        let field = cx.new(|cx| TextInput::new(window, cx).with_placeholder(t(placeholder)));
        let text = get(&mut c).clone();
        field.update(cx, |f, cx| f.set_text(text, cx));
        subs.push(cx.subscribe(&field, move |d, field, e: &InputEvent, cx| match e {
            InputEvent::Changed => {
                let text = field.read(cx).text().to_owned();
                d.change_typed(cx, move |s| {
                    if let Some(c) = command_mut(s, id) {
                        *FIELDS[k].2(c) = text;
                    }
                });
            }
            InputEvent::Cancel => cx.emit(SettingsEvent::Close),
            _ => {}
        }));
        fields.push(field);
    }
    d.parts_mut().custom.set_fields(id, fields.clone(), subs);
    fields
}

pub(crate) fn rows(
    d: &mut SettingsDialog,
    r: &mut Rows,
    s: &Settings,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) {
    let p = r.p();
    r.section(t("common.custom_commands"));
    let run_as_admin = filemar_platform::current().launcher().elevation().is_some();
    let commands = &s.tools.custom_commands;
    if !r.searching() {
        let add = primary_button("add-command", format!("+  {}", t("prefs.add_command")), p).on_click(cx.listener(
            |this, _, _, cx| {
                let command = CustomCommand { name: t("prefs.new_command").to_owned(), ..Default::default() };
                let id = command.id;
                SettingsStore::update(cx, |s| s.tools.custom_commands.push(command));
                this.parts_mut().custom.added(id);
            },
        ));
        let mut line = div().flex().items_center().gap(px(m::SETTINGS_SPACE_M + m::SETTINGS_SPACE_S)).child(add);
        if let Some((_, deleted)) = d.parts().custom.deleted() {
            line = line
                .child(div().text_color(p.text_secondary).child(filemar_i18n::tf!("common.deleted", deleted.name)))
                .child(link("undo-command", t("common.undo"), p).on_click(cx.listener(|this, _, _, cx| {
                    if let Some((at, command)) = this.parts_mut().custom.take_deleted() {
                        SettingsStore::update(cx, |s| {
                            s.tools.custom_commands.insert(at.min(s.tools.custom_commands.len()), command)
                        });
                    }
                })));
        }
        r.add(line);
        if commands.is_empty() {
            r.add(div().text_color(p.text_secondary).child(t("prefs.no_custom_commands_yet")));
        }
    }
    let count = commands.len();
    for (i, command) in commands.iter().enumerate() {
        if !r.visible(&[&command.name, &command.program, t("common.custom_commands")]) {
            continue;
        }
        let open = d.parts().custom.expanded() == Some(command.id);
        r.add(row(command, i, count, open, p, cx));
        if open {
            let fields = fields(d, command, window, cx);
            r.add(details(command, &fields, run_as_admin, p, window, cx));
        }
    }
    if r.visible(&[t("common.custom_commands"), t("prefs.placeholders")]) {
        r.add(
            help_text(t("prefs.programs_scripts_selection_current"), p)
                .pt(px(m::SETTINGS_SPACE_M + m::SETTINGS_SPACE_S)),
        );
        let mut chips = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(m::SETTINGS_SPACE_M))
            .child(help_text(t("prefs.placeholders"), p));
        for (k, (code, meaning)) in PLACEHOLDERS.into_iter().enumerate() {
            chips = chips.child(
                div()
                    .id(("placeholder", k))
                    .px(px(m::SETTINGS_SPACE_S))
                    .rounded(px(2.0))
                    .bg(mix(p.content, p.text, 0.06))
                    .text_size(px(m::FONT_SMALL))
                    .child(code)
                    .tooltip(Tooltip::text(t(meaning))),
            );
        }
        r.add(chips);
        r.add(help_text(t("prefs.paths_need_no_quotes"), p));
    }
}

/// One command as a list row: name and program, order and delete buttons; a click opens its details.
fn row(
    c: &CustomCommand,
    i: usize,
    count: usize,
    open: bool,
    p: &Palette,
    cx: &mut Context<SettingsDialog>,
) -> impl gpui::IntoElement {
    let name = if c.name.trim().is_empty() { t("prefs.new_command").to_owned() } else { c.name.clone() };
    let program = if c.program.is_empty() { t("prefs.no_program_yet").to_owned() } else { c.program.clone() };
    let id = c.id;
    let step = |step: Step| {
        cx.listener(move |_: &mut SettingsDialog, _: &gpui::ClickEvent, _, cx| {
            cx.stop_propagation();
            SettingsStore::update(cx, |s| {
                let list = &mut s.tools.custom_commands;
                let Some(at) = list.iter().position(|c| c.id == id) else { return };
                let other = match step {
                    Step::Previous => at.checked_sub(1),
                    Step::Next => Some(at + 1).filter(|&b| b < list.len()),
                };
                if let Some(other) = other {
                    list.swap(at, other);
                }
            });
        })
    };
    let up = small_button(("cmd-up", i), "↑", i > 0, p).tooltip(Tooltip::text(t("common.move_up")));
    let up = if i > 0 { up.on_click(step(Step::Previous)) } else { up };
    let down = small_button(("cmd-down", i), "↓", i + 1 < count, p).tooltip(Tooltip::text(t("common.move_down")));
    let down = if i + 1 < count { down.on_click(step(Step::Next)) } else { down };
    let delete =
        small_button(("cmd-delete", i), t("common.delete"), true, p).on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.flush_typed(cx);
            let mut removed = None;
            SettingsStore::update(cx, |s| {
                let list = &mut s.tools.custom_commands;
                removed = list.iter().position(|c| c.id == id).map(|at| (at, list.remove(at)));
            });
            this.parts_mut().custom.removed(removed);
        }));
    div()
        .id(("command", i))
        .flex()
        .items_center()
        .gap(px(m::SETTINGS_SPACE_M))
        .h(px(m::CONTROL_HEIGHT + 8.0))
        .px(px(m::SETTINGS_SPACE_M))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .when(open, |d| d.bg(mix(p.content, p.text, 0.06)))
        .hover(|s| s.bg(mix(p.content, p.text, 0.06)))
        .child(div().text_color(p.text_secondary).child(if open { "▾" } else { "▸" }))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(m::FONT_SMALL))
                .text_color(p.text_secondary)
                .child(program),
        )
        .child(up)
        .child(down)
        .child(delete)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.parts_mut().custom.set_expanded(if open { None } else { Some(id) });
            cx.notify();
        }))
}

/// The fields of one command.
fn details(
    c: &CustomCommand,
    fields: &[Entity<TextInput>],
    run_as_admin: bool,
    p: &Palette,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) -> Div {
    let mut out = div()
        .flex()
        .flex_col()
        .gap(px(m::SETTINGS_SPACE_M))
        .pl(px(m::SETTINGS_SPACE_XL + m::SETTINGS_SPACE_S))
        .pr(px(m::SETTINGS_SPACE_M))
        .pt(px(m::SETTINGS_SPACE_S))
        .pb(px(m::SETTINGS_SPACE_M));
    for ((label, _, _), field) in FIELDS.iter().zip(fields) {
        out = out.child(
            div()
                .flex()
                .items_center()
                .child(label_column(t(label), m::SETTINGS_LABEL_WIDTH))
                .child(text_field(field, p, window, cx).flex_1()),
        );
    }
    let targets = [
        (CommandTarget::FilesAndFolders, t("prefs.files_folders")),
        (CommandTarget::Files, t("prefs.files")),
        (CommandTarget::Folders, t("common.folders")),
    ];
    let id = c.id;
    let set = move |f: fn(&mut CustomCommand, bool), on: bool| {
        move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| {
            SettingsStore::update(cx, |s| {
                if let Some(c) = command_mut(s, id) {
                    f(c, on)
                }
            })
        }
    };
    out = out
        .child(div().flex().items_center().child(label_column(t("prefs.applies_to"), m::SETTINGS_LABEL_WIDTH)).child(
            radio_group("target", c.target, &targets, p, move |v, _, cx| {
                SettingsStore::update(cx, |s| {
                    if let Some(c) = command_mut(s, id) {
                        c.target = v;
                    }
                })
            }),
        ))
        .child(
            checkbox("ctx", c.in_context_menu, t("prefs.show_context_menu"), p)
                .on_click(set(|c, v| c.in_context_menu = v, !c.in_context_menu)),
        )
        .child(
            checkbox("bar", c.on_toolbar, t("prefs.show_button_command_bar"), p)
                .on_click(set(|c, v| c.on_toolbar = v, !c.on_toolbar)),
        )
        .child(
            checkbox("per", c.per_item, t("prefs.start_once_per_selected"), p)
                .on_click(set(|c, v| c.per_item = v, !c.per_item)),
        );
    if run_as_admin {
        out = out.child(
            checkbox("admin", c.run_as_admin, t("common.run_administrator"), p)
                .on_click(set(|c, v| c.run_as_admin = v, !c.run_as_admin)),
        );
    }
    out
}

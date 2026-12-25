//! Custom commands page: the user's own programs and scripts for the selection or the current folder (Tools menu,
//! context menu, command palette): "Add command" first, then one row per command that opens its details; deleting
//! can be undone. A short description and the placeholders follow below the list.

use super::dialog::SettingsDialog;
use super::parts::Parts;
use super::parts::list_editor::ListEditor;
use super::record_rows::{EditedList, EditedRecord, add, fields, remove, step, undo_line};
use super::rows::Rows;
use crate::app_state::settings_store::SettingsStore;
use crate::widgets::controls::{help_text, label_column, radio_group, small_button};
use crate::widgets::{TextInput, Tooltip, checkbox, primary_button, text_field};
use filemar_core::copy_path::PathStyle;
use filemar_core::custom_commands::{CustomCommand, CustomCommandId};
use filemar_core::program::{ArgTemplate, Placeholder, Program, RunAs, WorkingDir};
use filemar_core::records::RecordList;
use filemar_core::settings::Settings;
use filemar_core::step::Step;
use filemar_fs::listing::ExtList;
use filemar_i18n::{t, tr_mark};
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    Context, Div, Entity, FontWeight, InteractiveElement as _, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, Window, div, prelude::FluentBuilder as _, px,
};
use std::borrow::Cow;

/// A text field of a custom command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CommandField {
    Name,
    Program,
    Arguments,
    WorkingDir,
    Extensions,
}

impl CommandField {
    /// The field's label (message id).
    fn label(self) -> &'static str {
        match self {
            CommandField::Name => tr_mark!("common.name"),
            CommandField::Program => tr_mark!("prefs.program"),
            CommandField::Arguments => tr_mark!("prefs.arguments"),
            CommandField::WorkingDir => tr_mark!("prefs.working_folder"),
            CommandField::Extensions => tr_mark!("prefs.file_types"),
        }
    }
}

impl EditedList for CustomCommand {
    fn list(s: &mut Settings) -> &mut Vec<CustomCommand> {
        &mut s.tools.custom_commands
    }

    fn editor(parts: &Parts) -> &ListEditor<CustomCommand> {
        &parts.custom
    }

    fn editor_mut(parts: &mut Parts) -> &mut ListEditor<CustomCommand> {
        &mut parts.custom
    }

    fn name(&self) -> &str {
        &self.name
    }
}

impl EditedRecord for CustomCommand {
    type Field = CommandField;

    const FIELDS: &'static [CommandField] = &[
        CommandField::Name,
        CommandField::Program,
        CommandField::Arguments,
        CommandField::WorkingDir,
        CommandField::Extensions,
    ];

    fn placeholder(field: CommandField) -> &'static str {
        match field {
            CommandField::Name => t("prefs.e_g_open_vs"),
            CommandField::Program => t("prefs.e_g_code_full"),
            CommandField::Arguments => Placeholder::Paths.token(),
            CommandField::WorkingDir => t("prefs.current_folder"),
            CommandField::Extensions => t("prefs.e_g_jpg_png"),
        }
    }

    fn text(&self, field: CommandField) -> Cow<'_, str> {
        match field {
            CommandField::Name => Cow::Borrowed(&self.name),
            CommandField::Program => Cow::Owned(self.call.program.as_ref().map(Program::to_string).unwrap_or_default()),
            CommandField::Arguments => Cow::Owned(self.call.args.to_string()),
            CommandField::WorkingDir => Cow::Owned(self.call.working_dir.to_string()),
            CommandField::Extensions => Cow::Owned(self.extensions.to_string()),
        }
    }

    fn set_text(&mut self, field: CommandField, text: String) {
        match field {
            CommandField::Name => self.name = text,
            CommandField::Program => self.call.program = Program::new(&text),
            CommandField::Arguments => self.call.args = ArgTemplate::parse(&text, PathStyle::native()),
            CommandField::WorkingDir => self.call.working_dir = WorkingDir::parse(&text),
            CommandField::Extensions => self.extensions = ExtList::parse(&text),
        }
    }
}

/// Changes command `id` in the settings.
fn change(id: CustomCommandId, f: impl FnOnce(&mut CustomCommand), cx: &mut gpui::App) {
    SettingsStore::update(cx, |s| {
        if let Some(c) = s.tools.custom_commands.by_id_mut(id) {
            f(c);
        }
    });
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
        let new = primary_button("add-command", format!("+  {}", t("prefs.add_command")), p).on_click(cx.listener(
            |this, _, _, cx| {
                let command = CustomCommand { name: t("prefs.new_command").to_owned(), ..Default::default() };
                this.parts_mut().custom.set_expanded(Some(command.id));
                add(command, cx);
            },
        ));
        r.add(div().flex().child(new));
        undo_line::<CustomCommand>(d, r, "undo-command", cx);
        if commands.is_empty() {
            r.add(div().text_color(p.text_secondary).child(t("prefs.no_custom_commands_yet")));
        }
    }
    let count = commands.len();
    for (i, command) in commands.iter().enumerate() {
        let program = command.call.program.as_ref().map_or("", Program::as_str);
        if !r.visible(&[&command.name, program, t("common.custom_commands")]) {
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
        for (k, placeholder) in Placeholder::ALL.into_iter().enumerate() {
            chips = chips.child(
                div()
                    .id(("placeholder", k))
                    .px(px(m::SETTINGS_SPACE_S))
                    .rounded(px(2.0))
                    .bg(mix(p.content, p.text, 0.06))
                    .text_size(px(m::FONT_SMALL))
                    .child(placeholder.token())
                    .tooltip(Tooltip::text(t(placeholder.meaning()))),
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
    let program = c.call.program.as_ref().map_or_else(|| t("prefs.no_program_yet").to_owned(), Program::to_string);
    let id = c.id;
    let move_by = |by: Step| {
        cx.listener(move |_: &mut SettingsDialog, _: &gpui::ClickEvent, _, cx| {
            cx.stop_propagation();
            step::<CustomCommand>(id, by, cx);
        })
    };
    let up = small_button(("cmd-up", i), "↑", i > 0, p).tooltip(Tooltip::text(t("common.move_up")));
    let up = if i > 0 { up.on_click(move_by(Step::Previous)) } else { up };
    let down = small_button(("cmd-down", i), "↓", i + 1 < count, p).tooltip(Tooltip::text(t("common.move_down")));
    let down = if i + 1 < count { down.on_click(move_by(Step::Next)) } else { down };
    let delete =
        small_button(("cmd-delete", i), t("common.delete"), true, p).on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            remove::<CustomCommand>(this, id, cx);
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
    for (&field, input) in CustomCommand::FIELDS.iter().zip(fields) {
        out = out.child(
            div()
                .flex()
                .items_center()
                .child(label_column(t(field.label()), m::SETTINGS_LABEL_WIDTH))
                .child(text_field(input, p, window, cx).flex_1()),
        );
    }
    let id = c.id;
    let set = move |f: fn(&mut CustomCommand, bool), on: bool| {
        move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| change(id, |c| f(c, on), cx)
    };
    out = out
        .child(
            div()
                .flex()
                .items_center()
                .child(label_column(t("prefs.applies_to"), m::SETTINGS_LABEL_WIDTH))
                .child(radio_group("target", c.target, p, move |v, _, cx| change(id, |c| c.target = v, cx))),
        )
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
        out = out.child(checkbox("admin", c.run_as == RunAs::Admin, t("common.run_administrator"), p).on_click(set(
            |c, admin| c.run_as = if admin { RunAs::Admin } else { RunAs::Normal },
            c.run_as != RunAs::Admin,
        )));
    }
    out
}

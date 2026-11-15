//! Custom commands page: the user's own programs and scripts for the selection or the current folder (Tools menu,
//! context menu, command palette): "Add command" first, then one row per command that opens its details; deleting
//! can be undone. A short description and the placeholders follow below the list.

use super::SettingsDialog;
use super::rows::{Rows, update_settings, update_settings_typed};
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::controls::{help_text, label_column, link, radio_group, small_button};
use crate::widgets::{InputEvent, TextInput, Tooltip, checkbox, primary_button, text_field};
use filemar_core::custom_commands::{CommandTarget, CustomCommand};
use filemar_core::i18n::t;
use filemar_core::settings::Settings;
use filemar_core::tr_mark;
use gpui::{
    AppContext as _, Context, Div, Entity, FontWeight, InteractiveElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, prelude::FluentBuilder as _, px,
};

/// Placeholders of the arguments, each with what it stands for (shown as chips with a tooltip).
const PLACEHOLDERS: [(&str, &str); 6] = [
    ("{path}", tr_mark!("The first selected item (the folder if nothing is selected)")),
    ("{paths}", tr_mark!("All selected items")),
    ("{name}", tr_mark!("Name of the first selected item")),
    ("{nameNoExt}", tr_mark!("Name without extension")),
    ("{ext}", tr_mark!("Extension")),
    ("{folder}", tr_mark!("The current folder")),
];

/// The text fields of a command, in the order of [`FIELDS`].
type Fields = (usize, Vec<Entity<TextInput>>, Vec<Subscription>);

/// Label, placeholder and the field of [`CustomCommand`] of each text field.
/// The text of one field of a command.
type FieldAccess = fn(&mut CustomCommand) -> &mut String;

const FIELDS: [(&str, &str, FieldAccess); 5] = [
    (tr_mark!("Name"), tr_mark!("e.g. Open in VS Code"), |c| &mut c.name),
    (tr_mark!("Program"), tr_mark!("e.g. code, or the full path of a program or script"), |c| &mut c.program),
    (tr_mark!("Arguments"), "{paths}", |c| &mut c.arguments),
    (tr_mark!("Working folder"), tr_mark!("The current folder"), |c| &mut c.working_dir),
    (tr_mark!("File types"), tr_mark!("e.g. .jpg; .png (empty: all)"), |c| &mut c.extensions),
];

#[derive(Default)]
pub struct CustomPage {
    /// The command whose details are shown.
    expanded: Option<usize>,
    /// The last deleted command and where it was (offered for undo).
    deleted: Option<(usize, CustomCommand)>,
    fields: Option<Fields>,
}

impl CustomPage {
    /// The text fields of command `i` (created when its details open).
    fn fields(
        &mut self,
        i: usize,
        c: &CustomCommand,
        window: &mut Window,
        cx: &mut Context<SettingsDialog>,
    ) -> Vec<Entity<TextInput>> {
        if let Some((at, fields, _)) = &self.fields
            && *at == i
        {
            return fields.clone();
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
                    update_settings_typed(d, cx, move |s| {
                        if let Some(c) = s.custom_commands.get_mut(i) {
                            *FIELDS[k].2(c) = text;
                        }
                    });
                }
                InputEvent::Cancel => cx.emit(super::SettingsEvent::Close),
                _ => {}
            }));
            fields.push(field);
        }
        self.fields = Some((i, fields.clone(), subs));
        fields
    }
}

pub fn rows(d: &mut SettingsDialog, r: &mut Rows, s: &Settings, window: &mut Window, cx: &mut Context<SettingsDialog>) {
    let p = r.p;
    r.section(t("Custom commands"));
    let run_as_admin = Shared::get(cx).platform.capabilities().run_as_admin;
    let commands = &s.custom_commands;
    let page = &mut d.custom;
    if !r.searching() {
        let add = primary_button("add-command", format!("+  {}", t("Add command")), p).on_click(cx.listener(
            |this, _, _, cx| {
                let mut at = 0;
                update_settings(cx, |s| {
                    s.custom_commands.push(CustomCommand { name: t("New command").to_owned(), ..Default::default() });
                    at = s.custom_commands.len() - 1;
                });
                this.custom.expanded = Some(at);
                this.custom.fields = None;
            },
        ));
        let mut line = div().flex().items_center().gap(px(m::SETTINGS_SPACE_M + m::SETTINGS_SPACE_S)).child(add);
        if let Some((_, deleted)) = &page.deleted {
            line = line
                .child(div().text_color(p.text_secondary).child(filemar_core::tf!("“{}” deleted.", deleted.name)))
                .child(link("undo-command", t("Undo"), p).on_click(cx.listener(|this, _, _, cx| {
                    if let Some((at, command)) = this.custom.deleted.take() {
                        // Typed changes name commands by position: they land before positions shift.
                        this.flush_typed(cx);
                        update_settings(cx, |s| s.custom_commands.insert(at.min(s.custom_commands.len()), command));
                    }
                })));
        }
        r.add(line);
        if commands.is_empty() {
            r.add(div().text_color(p.text_secondary).child(t("No custom commands yet.")));
        }
    }
    let count = commands.len();
    for (i, command) in commands.iter().enumerate() {
        if !r.visible(&[&command.name, &command.program, t("Custom commands")]) {
            continue;
        }
        let open = page.expanded == Some(i);
        r.add(row(command, i, count, open, p, cx));
        if open {
            let fields = page.fields(i, command, window, cx);
            r.add(details(command, i, &fields, run_as_admin, p, window, cx));
        }
    }
    if r.visible(&[t("Custom commands"), t("Placeholders")]) {
        r.add(help_text(t("Programs and scripts for the selection or the current folder: in Tools, the context menu and the command palette."), p).pt(px(m::SETTINGS_SPACE_M + m::SETTINGS_SPACE_S)));
        let mut chips =
            div().flex().flex_wrap().items_center().gap(px(m::SETTINGS_SPACE_M)).child(help_text(t("Placeholders"), p));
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
        r.add(help_text(t("Paths need no quotes; environment variables are expanded."), p));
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
    let name = if c.name.trim().is_empty() { t("New command").to_owned() } else { c.name.clone() };
    let program = if c.program.is_empty() { t("No program yet").to_owned() } else { c.program.clone() };
    let swap = |a: usize, b: usize| {
        cx.listener(move |this: &mut SettingsDialog, _: &gpui::ClickEvent, _, cx| {
            cx.stop_propagation();
            this.flush_typed(cx);
            update_settings(cx, |s| s.custom_commands.swap(a, b));
            let page = &mut this.custom;
            page.expanded = page.expanded.map(|e| {
                if e == a {
                    b
                } else if e == b {
                    a
                } else {
                    e
                }
            });
            page.fields = None;
        })
    };
    let up = small_button(("cmd-up", i), "↑", i > 0, p).tooltip(Tooltip::text(t("Move up")));
    let up = if i > 0 { up.on_click(swap(i - 1, i)) } else { up };
    let down = small_button(("cmd-down", i), "↓", i + 1 < count, p).tooltip(Tooltip::text(t("Move down")));
    let down = if i + 1 < count { down.on_click(swap(i, i + 1)) } else { down };
    let delete = small_button(("cmd-delete", i), t("Delete"), true, p).on_click(cx.listener(move |this, _, _, cx| {
        cx.stop_propagation();
        this.flush_typed(cx);
        let mut removed = None;
        update_settings(cx, |s| {
            if i < s.custom_commands.len() {
                removed = Some(s.custom_commands.remove(i));
            }
        });
        this.custom.deleted = removed.map(|c| (i, c));
        this.custom.expanded = None;
        this.custom.fields = None;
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
            this.custom.expanded = if open { None } else { Some(i) };
            cx.notify();
        }))
}

/// The fields of one command.
fn details(
    c: &CustomCommand,
    i: usize,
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
        (CommandTarget::FilesAndFolders, t("Files and folders")),
        (CommandTarget::Files, t("Files")),
        (CommandTarget::Folders, t("Folders")),
    ];
    let set = move |f: fn(&mut CustomCommand, bool), on: bool| {
        move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| {
            update_settings(cx, |s| {
                if let Some(c) = s.custom_commands.get_mut(i) {
                    f(c, on)
                }
            })
        }
    };
    out = out
        .child(div().flex().items_center().child(label_column(t("Applies to"), m::SETTINGS_LABEL_WIDTH)).child(
            radio_group("target", c.target, &targets, p, move |v, _, cx| {
                update_settings(cx, |s| {
                    if let Some(c) = s.custom_commands.get_mut(i) {
                        c.target = v;
                    }
                })
            }),
        ))
        .child(
            checkbox("ctx", c.in_context_menu, t("Show in the context menu"), p)
                .on_click(set(|c, v| c.in_context_menu = v, !c.in_context_menu)),
        )
        .child(
            checkbox("bar", c.on_toolbar, t("Show as a button in the command bar"), p)
                .on_click(set(|c, v| c.on_toolbar = v, !c.on_toolbar)),
        )
        .child(
            checkbox("per", c.per_item, t("Start once per selected item"), p)
                .on_click(set(|c, v| c.per_item = v, !c.per_item)),
        );
    if run_as_admin {
        out = out.child(
            checkbox("admin", c.run_as_admin, t("Run as administrator"), p)
                .on_click(set(|c, v| c.run_as_admin = v, !c.run_as_admin)),
        );
    }
    out
}

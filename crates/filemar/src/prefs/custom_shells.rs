//! "Own shells" on the Shell page: programs the user adds as shells (name, program, arguments), offered after the
//! installed shells everywhere a shell is chosen (default shell, New shell ▸, the shell pane's menu). One row per
//! shell with Remove, and a button that adds an empty row.

use super::dialog::{SettingsDialog, SettingsEvent};
use super::rows::Rows;
use crate::app_state::settings_store::SettingsStore;
use crate::widgets::controls::{help_text, small_button};
use crate::widgets::{InputEvent, TextInput, text_field};
use filemar_core::launch::{CustomShell, CustomShellId};
use filemar_core::settings::Settings;
use filemar_i18n::t;
use filemar_i18n::tr_mark;
use filemar_ui_base::theme::metrics as m;
use gpui::{
    AppContext as _, Context, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

/// The text of one field of a shell.
type FieldAccess = fn(&mut CustomShell) -> &mut String;

/// Placeholder and the field of [`CustomShell`] of each text field.
const FIELDS: [(&str, FieldAccess); 3] = [
    (tr_mark!("common.name"), |c| &mut c.name),
    (tr_mark!("prefs.program"), |c| &mut c.program),
    (tr_mark!("prefs.arguments"), |c| &mut c.arguments),
];

/// Makes the text fields of the shells unless they are made for this many.
fn make_fields(d: &mut SettingsDialog, shells: &[CustomShell], window: &mut Window, cx: &mut Context<SettingsDialog>) {
    let ids: Vec<CustomShellId> = shells.iter().map(|x| x.id).collect();
    if d.parts().custom_shells.has_fields_for(&ids) {
        return;
    }
    let (mut all, mut subs) = (Vec::new(), Vec::new());
    for shell in shells {
        let (id, mut shell) = (shell.id, shell.clone());
        let row = FIELDS.map(|(placeholder, get)| {
            let field = cx.new(|cx| TextInput::new(window, cx).with_placeholder(t(placeholder)));
            let text = get(&mut shell).clone();
            field.update(cx, |f, cx| f.set_text(text, cx));
            field
        });
        for (k, field) in row.iter().enumerate() {
            subs.push(cx.subscribe(field, move |d, field, e: &InputEvent, cx| match e {
                InputEvent::Changed => {
                    let text = field.read(cx).text().to_owned();
                    d.change_typed(cx, move |s| {
                        if let Some(shell) = s.terminal.custom_shells.iter_mut().find(|x| x.id == id) {
                            *FIELDS[k].1(shell) = text;
                        }
                    });
                }
                InputEvent::Cancel => cx.emit(SettingsEvent::Close),
                _ => {}
            }));
        }
        all.push(row);
    }
    d.parts_mut().custom_shells.set_fields(ids, all, subs);
}

pub(crate) fn rows(
    d: &mut SettingsDialog,
    r: &mut Rows,
    s: &Settings,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) {
    let p = r.p();
    r.section(t("prefs.own_shells"));
    if !r.visible(&[t("prefs.own_shells"), t("prefs.own_shells_help"), t("prefs.add_shell")]) {
        return;
    }
    r.add(help_text(t("prefs.own_shells_help"), p));
    make_fields(d, &s.terminal.custom_shells, window, cx);
    let rows = s.terminal.custom_shells.iter().zip(d.parts().custom_shells.fields()).enumerate();
    for (i, (shell, [name, program, arguments])) in rows {
        let id = shell.id;
        let remove = small_button(("custom-shell-remove", i), t("prefs.remove"), true, p).on_click(cx.listener(
            move |this, _, _, cx| {
                this.flush_typed(cx);
                SettingsStore::update(cx, |s| s.terminal.custom_shells.retain(|x| x.id != id));
                this.parts_mut().custom_shells.forget_fields();
            },
        ));
        r.add(
            div()
                .flex()
                .items_center()
                .gap(px(m::SETTINGS_SPACE_M))
                .child(div().w(px(150.0)).child(text_field(name, p, window, cx)))
                .child(div().flex_1().min_w_0().child(text_field(program, p, window, cx)))
                .child(div().w(px(150.0)).child(text_field(arguments, p, window, cx)))
                .child(remove),
        );
    }
    let add = small_button("custom-shell-add", format!("+ {}", t("prefs.add_shell")), true, p).on_click(cx.listener(
        |this, _, _, cx| {
            this.flush_typed(cx);
            SettingsStore::update(cx, |s| s.terminal.custom_shells.push(CustomShell::default()));
            this.parts_mut().custom_shells.forget_fields();
        },
    ));
    r.add(div().flex().child(add));
}

//! "Own shells" on the Shell page: programs the user adds as shells (name, program, arguments), offered after the
//! installed shells everywhere a shell is chosen (default shell, New shell ▸, the shell pane's menu). One row per
//! shell with Remove, and a button that adds an empty row.

use super::SettingsDialog;
use super::rows::{Rows, update_settings, update_settings_typed};
use crate::theme::metrics as m;
use crate::widgets::controls::{help_text, small_button};
use crate::widgets::{InputEvent, TextInput, text_field};
use filemar_core::launch::CustomShell;
use filemar_core::settings::Settings;
use filemar_i18n::t;
use filemar_i18n::tr_mark;
use gpui::{
    AppContext as _, Context, Entity, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription,
    Window, div, px,
};

/// The text of one field of a shell.
type FieldAccess = fn(&mut CustomShell) -> &mut String;

/// Placeholder and the field of [`CustomShell`] of each text field.
const FIELDS: [(&str, FieldAccess); 3] = [
    (tr_mark!("common.name"), |c| &mut c.name),
    (tr_mark!("prefs.program"), |c| &mut c.program),
    (tr_mark!("prefs.arguments"), |c| &mut c.arguments),
];

/// The text fields of every shell (made for this many shells) and their subscriptions.
type Fields = (usize, Vec<[Entity<TextInput>; 3]>, Vec<Subscription>);

#[derive(Default)]
pub(super) struct CustomShellsPage {
    fields: Option<Fields>,
}

impl CustomShellsPage {
    /// Drops the text fields (the settings were replaced); they are made again when shown.
    pub(super) fn forget_fields(&mut self) {
        self.fields = None;
    }

    fn fields(&mut self, shells: &[CustomShell], window: &mut Window, cx: &mut Context<SettingsDialog>) {
        if self.fields.as_ref().is_some_and(|(n, ..)| *n == shells.len()) {
            return;
        }
        let (mut all, mut subs) = (Vec::new(), Vec::new());
        for (i, shell) in shells.iter().enumerate() {
            let mut shell = shell.clone();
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
                        update_settings_typed(d, cx, move |s| {
                            if let Some(shell) = s.custom_shells.get_mut(i) {
                                *FIELDS[k].1(shell) = text;
                            }
                        });
                    }
                    InputEvent::Cancel => cx.emit(super::SettingsEvent::Close),
                    _ => {}
                }));
            }
            all.push(row);
        }
        self.fields = Some((shells.len(), all, subs));
    }
}

pub(super) fn rows(
    d: &mut SettingsDialog,
    r: &mut Rows,
    s: &Settings,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) {
    let p = r.p;
    r.section(t("prefs.own_shells"));
    if !r.visible(&[t("prefs.own_shells"), t("prefs.own_shells_help"), t("prefs.add_shell")]) {
        return;
    }
    r.add(help_text(t("prefs.own_shells_help"), p));
    d.custom_shells.fields(&s.custom_shells, window, cx);
    if let Some((_, fields, _)) = &d.custom_shells.fields {
        for (i, [name, program, arguments]) in fields.iter().enumerate() {
            let remove = small_button(("custom-shell-remove", i), t("prefs.remove"), true, p).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.flush_typed(cx);
                    update_settings(cx, |s| {
                        if i < s.custom_shells.len() {
                            s.custom_shells.remove(i);
                        }
                    });
                    this.custom_shells.fields = None;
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
    }
    let add = small_button("custom-shell-add", format!("+ {}", t("prefs.add_shell")), true, p).on_click(cx.listener(
        |this, _, _, cx| {
            this.flush_typed(cx);
            update_settings(cx, |s| s.custom_shells.push(CustomShell::default()));
            this.custom_shells.fields = None;
        },
    ));
    r.add(div().flex().child(add));
}

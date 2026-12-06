//! "Own shells" on the Shell page: programs the user adds as shells (name, program, arguments), offered after the
//! installed shells everywhere a shell is chosen (default shell, New shell ▸, the shell pane's menu). One row per
//! shell with Remove (and Undo), and a button that adds an empty row.

use super::dialog::SettingsDialog;
use super::record_rows::{add, program_rows};
use super::rows::Rows;
use crate::widgets::controls::{help_text, small_button};
use filemar_core::launch::CustomShell;
use filemar_core::settings::Settings;
use filemar_i18n::t;
use gpui::{Context, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div};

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
    program_rows(d, r, &s.terminal.custom_shells, "custom-shell", 150.0, window, cx);
    let add_shell = small_button("custom-shell-add", format!("+ {}", t("prefs.add_shell")), true, p)
        .on_click(|_, _, cx| add(CustomShell::default(), cx));
    r.add(div().flex().child(add_shell));
}

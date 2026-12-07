//! "Open with for folders" on the Files and folders page: the programs the context menu's "Open with ▸" offers for a
//! folder. One row per program (name, program, arguments with the folder's placeholder) with Remove (and Undo);
//! below, the file managers, terminals and editors found on this computer can be added with one click, or any other
//! program.

use super::dialog::SettingsDialog;
use super::msg::Msg;
use super::record_rows::{add, program_rows};
use super::rows::Rows;
use crate::widgets::controls::{help_text, small_button};
use filemar_core::copy_path::PathStyle;
use filemar_core::folder_apps::{FolderApp, FolderAppId};
use filemar_core::program::{ArgTemplate, Program};
use filemar_core::settings::Settings;
use filemar_i18n::t;
use filemar_ui_base::theme::metrics as m;
use gpui::{Context, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, px};

pub(crate) fn rows(
    d: &mut SettingsDialog,
    r: &mut Rows,
    s: &Settings,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) {
    let p = r.p();
    r.section(t("prefs.open_with_folders"));
    if !r.visible(&[t("prefs.open_with_folders"), t("prefs.keywords_folder_apps")]) {
        return;
    }
    r.add(help_text(t("prefs.open_with_folders_help"), p));
    if d.parts_mut().folder_apps.begin_lookup() {
        let (platform, tx) = (filemar_platform::current(), d.sender());
        filemar_ui_base::worker::spawn("folder-programs", move || {
            let _ = tx.unbounded_send(Msg::FolderPrograms(platform.launcher().folder_programs()));
        });
    }
    let apps = &s.tools.folder_apps;
    program_rows(d, r, apps, "folder-app", 170.0, window, cx);
    let mut line =
        div().flex().flex_wrap().items_center().gap(px(m::SETTINGS_SPACE_M)).child(help_text(t("prefs.add_label"), p));
    let found = d.parts().folder_apps.programs();
    for (k, program) in found.iter().enumerate() {
        let found = Program::new(&program.program);
        if found.is_some() && apps.iter().any(|a| a.call.program == found) {
            continue;
        }
        let args = ArgTemplate::parse(&program.arguments, PathStyle::native());
        let app = FolderApp::new(program.name.clone(), found, args);
        line = line.child(
            small_button(("folder-app-add", k), format!("+ {}", program.name), true, p)
                .on_click(move |_, _, cx| add(FolderApp { id: FolderAppId::new(), ..app.clone() }, cx)),
        );
    }
    if d.parts().folder_apps.looking() {
        line = line.child(help_text(t("prefs.looking_programs"), p));
    }
    line = line.child(
        small_button("folder-app-other", format!("+ {}", t("prefs.other_program")), true, p)
            .on_click(|_, _, cx| add(FolderApp::default(), cx)),
    );
    r.add(line);
}

//! "Open with for folders" on the Files and folders page: the programs the context menu's "Open with ▸" offers for a
//! folder. One row per program (name, program, arguments with `{path}` for the folder) with Remove; below, the file
//! managers, terminals and editors found on this computer can be added with one click, or any other program.

use super::dialog::{SettingsDialog, SettingsEvent};
use super::msg::Msg;
use super::rows::Rows;
use crate::app_state::settings_store::SettingsStore;
use crate::widgets::controls::{help_text, small_button};
use crate::widgets::{InputEvent, TextInput, text_field};
use filemar_core::folder_apps::{FolderApp, FolderAppId};
use filemar_core::settings::Settings;
use filemar_i18n::t;
use filemar_i18n::tr_mark;
use filemar_ui_base::theme::metrics as m;
use gpui::{
    AppContext as _, Context, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

/// The text of one field of a program.
type FieldAccess = fn(&mut FolderApp) -> &mut String;

/// Placeholder and the field of [`FolderApp`] of each text field.
const FIELDS: [(&str, FieldAccess); 3] = [
    (tr_mark!("common.name"), |a| &mut a.name),
    (tr_mark!("prefs.program"), |a| &mut a.program),
    ("{path}", |a| &mut a.arguments),
];

/// Makes the text fields of the programs unless they are made for this many.
fn make_fields(d: &mut SettingsDialog, apps: &[FolderApp], window: &mut Window, cx: &mut Context<SettingsDialog>) {
    let ids: Vec<FolderAppId> = apps.iter().map(|x| x.id).collect();
    if d.parts().folder_apps.has_fields_for(&ids) {
        return;
    }
    let (mut all, mut subs) = (Vec::new(), Vec::new());
    for app in apps {
        let (id, mut app) = (app.id, app.clone());
        let row = FIELDS.map(|(placeholder, get)| {
            let field = cx.new(|cx| TextInput::new(window, cx).with_placeholder(t(placeholder)));
            let text = get(&mut app).clone();
            field.update(cx, |f, cx| f.set_text(text, cx));
            field
        });
        for (k, field) in row.iter().enumerate() {
            subs.push(cx.subscribe(field, move |d, field, e: &InputEvent, cx| match e {
                InputEvent::Changed => {
                    let text = field.read(cx).text().to_owned();
                    d.change_typed(cx, move |s| {
                        if let Some(app) = s.tools.folder_apps.iter_mut().find(|x| x.id == id) {
                            *FIELDS[k].1(app) = text;
                        }
                    });
                }
                InputEvent::Cancel => cx.emit(SettingsEvent::Close),
                _ => {}
            }));
        }
        all.push(row);
    }
    d.parts_mut().folder_apps.set_fields(ids, all, subs);
}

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
    make_fields(d, apps, window, cx);
    for (i, (app, [name, program, arguments])) in apps.iter().zip(d.parts().folder_apps.fields()).enumerate() {
        let id = app.id;
        let remove = small_button(("folder-app-remove", i), t("prefs.remove"), true, p).on_click(cx.listener(
            move |this, _, _, cx| {
                this.flush_typed(cx);
                SettingsStore::update(cx, |s| s.tools.folder_apps.retain(|x| x.id != id));
                this.parts_mut().folder_apps.forget_fields();
            },
        ));
        r.add(
            div()
                .flex()
                .items_center()
                .gap(px(m::SETTINGS_SPACE_M))
                .child(div().w(px(170.0)).child(text_field(name, p, window, cx)))
                .child(div().flex_1().min_w_0().child(text_field(program, p, window, cx)))
                .child(div().w(px(170.0)).child(text_field(arguments, p, window, cx)))
                .child(remove),
        );
    }
    let mut add =
        div().flex().flex_wrap().items_center().gap(px(m::SETTINGS_SPACE_M)).child(help_text(t("prefs.add_label"), p));
    let found = d.parts().folder_apps.programs();
    for (k, program) in found.iter().enumerate() {
        if apps.iter().any(|a| a.program == program.program) {
            continue;
        }
        let app = FolderApp {
            name: program.name.clone(),
            program: program.program.clone(),
            arguments: program.arguments.clone(),
            ..FolderApp::default()
        };
        add = add.child(small_button(("folder-app-add", k), format!("+ {}", program.name), true, p).on_click(
            cx.listener(move |this, _, _, cx| {
                this.flush_typed(cx);
                let app = FolderApp { id: FolderAppId::new(), ..app.clone() };
                SettingsStore::update(cx, |s| s.tools.folder_apps.push(app));
                this.parts_mut().folder_apps.forget_fields();
            }),
        ));
    }
    if d.parts().folder_apps.looking() {
        add = add.child(help_text(t("prefs.looking_programs"), p));
    }
    add = add.child(small_button("folder-app-other", format!("+ {}", t("prefs.other_program")), true, p).on_click(
        cx.listener(|this, _, _, cx| {
            this.flush_typed(cx);
            SettingsStore::update(cx, |s| s.tools.folder_apps.push(FolderApp::default()));
            this.parts_mut().folder_apps.forget_fields();
        }),
    ));
    r.add(add);
}

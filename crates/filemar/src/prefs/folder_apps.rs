//! "Open with for folders" on the Files and folders page: the programs the context menu's "Open with ▸" offers for a
//! folder. One row per program (name, program, arguments with `{path}` for the folder) with Remove; below, the file
//! managers, terminals and editors found on this computer can be added with one click, or any other program.

use super::rows::{Rows, update_settings, update_settings_typed};
use super::{Msg, SettingsDialog};
use crate::theme::metrics as m;
use crate::widgets::controls::{help_text, small_button};
use crate::widgets::{InputEvent, TextInput, text_field};
use filemar_core::folder_apps::FolderApp;
use filemar_core::settings::Settings;
use filemar_i18n::t;
use filemar_i18n::tr_mark;
use filemar_platform::FolderProgram;
use gpui::{
    AppContext as _, Context, Entity, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription,
    Window, div, px,
};

/// The text of one field of a program.
type FieldAccess = fn(&mut FolderApp) -> &mut String;

/// Placeholder and the field of [`FolderApp`] of each text field.
const FIELDS: [(&str, FieldAccess); 3] = [
    (tr_mark!("common.name"), |a| &mut a.name),
    (tr_mark!("prefs.program"), |a| &mut a.program),
    ("{path}", |a| &mut a.arguments),
];

/// The text fields of every program (made for this many programs) and their subscriptions.
type Fields = (usize, Vec<[Entity<TextInput>; 3]>, Vec<Subscription>);

#[derive(Default)]
pub(super) struct FolderAppsPage {
    /// The programs found on this computer (`None` until the worker answered).
    found: Option<Vec<FolderProgram>>,
    looking: bool,
    fields: Option<Fields>,
}

impl FolderAppsPage {
    /// Drops the text fields (the settings were replaced); they are made again when shown.
    pub(super) fn forget_fields(&mut self) {
        self.fields = None;
    }

    /// The worker's answer.
    pub(super) fn found(&mut self, programs: Vec<FolderProgram>) {
        self.found = Some(programs);
        self.looking = false;
    }

    fn fields(&mut self, apps: &[FolderApp], window: &mut Window, cx: &mut Context<SettingsDialog>) {
        if self.fields.as_ref().is_some_and(|(n, ..)| *n == apps.len()) {
            return;
        }
        let (mut all, mut subs) = (Vec::new(), Vec::new());
        for (i, app) in apps.iter().enumerate() {
            let mut app = app.clone();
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
                        update_settings_typed(d, cx, move |s| {
                            if let Some(app) = s.folder_apps.get_mut(i) {
                                *FIELDS[k].1(app) = text;
                            }
                        });
                    }
                    InputEvent::Cancel => cx.emit(super::SettingsEvent::Close),
                    _ => {}
                }));
            }
            all.push(row);
        }
        self.fields = Some((apps.len(), all, subs));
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
    r.section(t("prefs.open_with_folders"));
    if !r.visible(&[t("prefs.open_with_folders"), t("prefs.keywords_folder_apps")]) {
        return;
    }
    r.add(help_text(t("prefs.open_with_folders_help"), p));
    if d.folder_apps.found.is_none() && !d.folder_apps.looking {
        d.folder_apps.looking = true;
        let (platform, tx) = (filemar_platform::current(), d.tx.clone());
        crate::worker::spawn("folder-programs", move || {
            let _ = tx.unbounded_send(Msg::FolderPrograms(platform.launcher().folder_programs()));
        });
    }
    let apps = &s.folder_apps;
    d.folder_apps.fields(apps, window, cx);
    if let Some((_, fields, _)) = &d.folder_apps.fields {
        for (i, [name, program, arguments]) in fields.iter().enumerate() {
            let remove = small_button(("folder-app-remove", i), t("prefs.remove"), true, p).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.flush_typed(cx);
                    update_settings(cx, |s| {
                        if i < s.folder_apps.len() {
                            s.folder_apps.remove(i);
                        }
                    });
                    this.folder_apps.fields = None;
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
    }
    let mut add =
        div().flex().flex_wrap().items_center().gap(px(m::SETTINGS_SPACE_M)).child(help_text(t("prefs.add_label"), p));
    let found = d.folder_apps.found.as_deref().unwrap_or_default();
    for (k, program) in found.iter().enumerate() {
        if apps.iter().any(|a| a.program == program.program) {
            continue;
        }
        let app = FolderApp {
            name: program.name.clone(),
            program: program.program.clone(),
            arguments: program.arguments.clone(),
        };
        add = add.child(small_button(("folder-app-add", k), format!("+ {}", program.name), true, p).on_click(
            cx.listener(move |this, _, _, cx| {
                this.flush_typed(cx);
                let app = app.clone();
                update_settings(cx, |s| s.folder_apps.push(app));
                this.folder_apps.fields = None;
            }),
        ));
    }
    if d.folder_apps.looking {
        add = add.child(help_text(t("prefs.looking_programs"), p));
    }
    add = add.child(small_button("folder-app-other", format!("+ {}", t("prefs.other_program")), true, p).on_click(
        cx.listener(|this, _, _, cx| {
            this.flush_typed(cx);
            update_settings(cx, |s| s.folder_apps.push(FolderApp::default()));
            this.folder_apps.fields = None;
        }),
    ));
    r.add(add);
}

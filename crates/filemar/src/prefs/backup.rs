//! The "Settings" page of the settings window: export the settings to a file and replace them with an exported file, and
//! open the settings folder. The file is chosen in the system's file dialog (which itself asks before overwriting an
//! existing file); reading and writing run on a worker and the result shows below the buttons. The current settings
//! are replaced only after a question, and a copy of them is kept next to `settings.toml`.

use super::rows::Rows;
use super::{Msg, SettingsDialog};
use crate::shared::Shared;
use crate::theme::metrics as m;
use crate::widgets::controls::{disabled_button, error_color, help_text};
use crate::widgets::{button, primary_button};
use filemar_core::settings::Settings;
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_platform::ParentWindow;
use futures::channel::mpsc::UnboundedSender;
use gpui::{
    BorrowAppContext as _, Context, ParentElement as _, PathPromptOptions, StatefulInteractiveElement as _,
    Styled as _, div, px,
};
use std::path::PathBuf;

/// The copy of the settings an import replaces, in the config folder.
const BEFORE_IMPORT: &str = "settings.before-import.toml";

/// The file name the export dialog suggests.
const EXPORT_NAME: &str = "filemar-settings.toml";

pub(crate) enum Done {
    Exported(PathBuf),
    /// The file was read: its settings and the values this version could not read.
    Read(Box<Settings>, PathBuf, Vec<String>),
    /// The current settings are saved as the second path; the first one's settings replace them.
    Imported(Box<Settings>, PathBuf, PathBuf),
    Failed(String),
    /// The file dialog was closed without a choice.
    Canceled,
}

/// An import that waits for the user's answer: the file's settings, the file, the values that could not be read.
struct Replace(Box<Settings>, PathBuf, Vec<String>);

#[derive(Default)]
pub(super) struct Backup {
    /// A file dialog or a worker is busy.
    running: bool,
    question: Option<Replace>,
    /// The last result: text and whether it is an error.
    message: Option<(String, bool)>,
}

impl Backup {
    pub(super) fn rows(
        &mut self,
        r: &mut Rows,
        settings: &Settings,
        tx: UnboundedSender<Msg>,
        cx: &mut Context<SettingsDialog>,
    ) {
        r.section(t("prefs.back_up_settings"));
        let help = t("prefs.exports_theme_shortcuts_favorites");
        let (export_label, import_label) = (t("prefs.export_dialog"), t("prefs.import_dialog"));
        if !r.visible(&[t("prefs.back_up_settings"), export_label, import_label, help]) {
            return;
        }
        let p = r.p;
        r.add(help_text(help, p));
        let line = div().flex().items_center().gap(px(m::SETTINGS_SPACE_M));
        let line = if self.running || self.question.is_some() {
            line.child(disabled_button("export", export_label, p)).child(disabled_button("import", import_label, p))
        } else {
            let (settings, export_tx, import_tx) = (settings.clone(), tx.clone(), tx.clone());
            line.child(button("export", export_label, p).on_click(cx.listener(move |this, _, _, cx| {
                this.backup.export(settings.clone(), export_tx.clone(), cx);
            })))
            .child(button("import", import_label, p).on_click(cx.listener(move |this, _, _, cx| {
                this.backup.import(import_tx.clone(), cx);
            })))
        };
        r.add(line);
        if let Some(Replace(_, path, dropped)) = &self.question {
            let copy = Shared::get(cx).config_dir.join(BEFORE_IMPORT);
            let mut text = tf!("prefs.replace_all_current_settings", path.display(), copy.display());
            if !dropped.is_empty() {
                text.push(' ');
                text.push_str(&tf!("prefs.version_cannot_read", dropped.join(", ")));
            }
            let current = settings.clone();
            r.add(help_text(text, p).text_color(p.text));
            r.add(
                div()
                    .flex()
                    .gap(px(m::SETTINGS_SPACE_M))
                    .child(primary_button("backup-yes", t("prefs.replace_settings"), p).on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.backup.replace(current.clone(), tx.clone(), cx);
                            cx.notify();
                        },
                    )))
                    .child(button("backup-no", t("common.cancel"), p).on_click(cx.listener(|this, _, _, cx| {
                        this.backup.question = None;
                        cx.notify();
                    }))),
            );
        }
        if let Some((text, error)) = &self.message {
            r.add(help_text(text.clone(), p).text_color(if *error { error_color(p) } else { p.text_secondary }));
        }
    }

    /// Asks where to save `settings` and writes them there.
    fn export(&mut self, settings: Settings, tx: UnboundedSender<Msg>, cx: &mut Context<SettingsDialog>) {
        self.start();
        let home = std::env::home_dir().unwrap_or_default();
        let chosen = cx.prompt_for_new_path(&home, Some(EXPORT_NAME));
        cx.spawn(async move |_, _| {
            let path = match chosen.await {
                Ok(Ok(Some(path))) => path,
                Ok(Err(e)) => return send(&tx, dialog_failed(e)),
                _ => return send(&tx, Done::Canceled),
            };
            crate::worker::spawn("settings-export", move || {
                let done = match settings.export(&path) {
                    Ok(()) => Done::Exported(path),
                    Err(e) => Done::Failed(e.to_string()),
                };
                send(&tx, done);
            });
        })
        .detach();
        cx.notify();
    }

    /// Asks for an exported file and reads it; the question to replace the settings follows.
    fn import(&mut self, tx: UnboundedSender<Msg>, cx: &mut Context<SettingsDialog>) {
        self.start();
        let case = filemar_platform::current().path_case();
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t("prefs.import").into()),
        };
        let chosen = cx.prompt_for_paths(options);
        cx.spawn(async move |_, _| {
            let path = match chosen.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(e)) => return send(&tx, dialog_failed(e)),
                _ => None,
            };
            let Some(path) = path else { return send(&tx, Done::Canceled) };
            crate::worker::spawn("settings-import", move || {
                let done = match Settings::import(&path, case) {
                    Ok((settings, dropped)) => Done::Read(Box::new(settings), path, dropped),
                    Err(e) => Done::Failed(e.to_string()),
                };
                send(&tx, done);
            });
        })
        .detach();
        cx.notify();
    }

    fn start(&mut self) {
        self.running = true;
        self.message = None;
    }

    /// The user said yes to replacing the settings; `current` are the settings in use.
    fn replace(&mut self, current: Settings, tx: UnboundedSender<Msg>, cx: &mut Context<SettingsDialog>) {
        let Some(Replace(settings, path, _)) = self.question.take() else { return };
        self.running = true;
        let copy = Shared::get(cx).config_dir.join(BEFORE_IMPORT);
        crate::worker::spawn("settings-import", move || {
            // No copy, no import: the current settings would be gone for good.
            let done = match current.export(&copy) {
                Ok(()) => Done::Imported(settings, path, copy),
                Err(e) => Done::Failed(e.to_string()),
            };
            send(&tx, done);
        });
    }

    /// A file dialog or a worker finished. Returns true when settings were imported.
    pub(super) fn done(&mut self, done: Done, cx: &mut Context<SettingsDialog>) -> bool {
        self.running = false;
        let imported = matches!(done, Done::Imported(..));
        self.message = match done {
            Done::Exported(path) => Some((tf!("prefs.saved", path.display()), false)),
            Done::Read(settings, path, dropped) => {
                self.question = Some(Replace(settings, path, dropped));
                None
            }
            Done::Imported(settings, path, copy) => {
                cx.update_global::<Shared, _>(|s, cx| {
                    s.settings = *settings;
                    s.save_settings(cx);
                });
                cx.refresh_windows();
                Some((tf!("prefs.settings_use_now_previous", path.display(), copy.display()), false))
            }
            Done::Failed(e) => Some((tf!("common.did_not_work", e), true)),
            Done::Canceled => None,
        };
        imported
    }
}

fn send(tx: &UnboundedSender<Msg>, done: Done) {
    let _ = tx.unbounded_send(Msg::Backup(done));
}

fn dialog_failed(e: impl std::fmt::Display) -> Done {
    Done::Failed(tf!("prefs.file_dialog_could_not", e))
}

/// Where the settings live, with a button that opens the folder.
pub(super) fn folder_rows(r: &mut Rows, cx: &mut Context<SettingsDialog>) {
    let p = r.p;
    let shared = Shared::get(cx);
    let (platform, config_dir) = (filemar_platform::current(), shared.config_dir.clone());
    r.section(t("prefs.settings_folder"));
    let folder = config_dir.to_string_lossy().into_owned();
    let label = t("prefs.open_settings_folder");
    if r.visible(&[label, &folder]) {
        let open = button("open-config", label, p).on_click(move |_, _, _| {
            // filemar's own settings folder.
            let dir = filemar_fs::path::LocalPath::from_system(config_dir.clone());
            // Opening may start another program: keep it off the UI thread.
            crate::worker::spawn("open-config", move || {
                if let Err(e) = platform.launcher().open(&dir, ParentWindow(0)) {
                    crate::notice::error(tf!("common.cannot_open", dir.display(), e));
                }
            });
        });
        r.setting(&folder, "", open);
    }
}

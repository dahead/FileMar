//! "Back up settings" (about page): export the settings to a file and replace them with an exported file. Reading
//! and writing run on a worker; the result shows below the buttons. Nothing is replaced without a question: an
//! existing export file, and the current settings (a copy of them is kept next to `settings.toml`).

use super::rows::Rows;
use super::{Msg, SettingsDialog};
use crate::shared::Shared;
use crate::theme::metrics as m;
use crate::widgets::controls::{error_color, help_text};
use crate::widgets::{InputEvent, TextInput, button, primary_button, text_field};
use filemar_core::i18n::t;
use filemar_core::settings::Settings;
use filemar_core::tf;
use futures::channel::mpsc::UnboundedSender;
use gpui::{
    AppContext as _, BorrowAppContext as _, Context, Entity, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div, px,
};
use std::path::PathBuf;

/// The copy of the settings an import replaces, in the config folder.
const BEFORE_IMPORT: &str = "settings.before-import.toml";

pub enum Done {
    Exported(PathBuf),
    /// The export file exists already.
    Exists(PathBuf),
    /// The file was read: its settings and the values this version could not read.
    Read(Box<Settings>, PathBuf, Vec<String>),
    /// The current settings are saved as the second path; the first one's settings replace them.
    Imported(Box<Settings>, PathBuf, PathBuf),
    Failed(String),
}

/// What waits for the user's answer.
enum Question {
    Overwrite(PathBuf),
    Replace(Box<Settings>, PathBuf, Vec<String>),
}

#[derive(Default)]
pub struct Backup {
    path: Option<(Entity<TextInput>, Subscription)>,
    running: bool,
    question: Option<Question>,
    /// The last result: text and whether it is an error.
    message: Option<(String, bool)>,
}

impl Backup {
    pub fn rows(
        &mut self,
        r: &mut Rows,
        settings: &Settings,
        tx: UnboundedSender<Msg>,
        window: &mut Window,
        cx: &mut Context<SettingsDialog>,
    ) {
        r.section(t("Back up settings"));
        let help =
            t("Exports theme, shortcuts, favorites and all other settings to a file, or replaces them with one.");
        if !r.visible(&[t("Back up settings"), t("Export"), t("Import"), help]) {
            return;
        }
        let p = r.p;
        let field = self.path_field(window, cx);
        r.add(help_text(help, p));
        let (export_tx, import_tx) = (tx.clone(), tx.clone());
        let (export_field, import_field) = (field.clone(), field.clone());
        let export = button("export", t("Export"), p);
        let import = button("import", t("Import"), p);
        let (export, import) = if self.running || self.question.is_some() {
            (
                crate::widgets::controls::disabled_button("export", t("Export"), p),
                crate::widgets::controls::disabled_button("import", t("Import"), p),
            )
        } else {
            let settings = settings.clone();
            (
                export.on_click(cx.listener(move |this, _, _, cx| {
                    let path = target(export_field.read(cx).text());
                    this.backup.start_export(path, false, settings.clone(), export_tx.clone());
                    cx.notify();
                })),
                import.on_click(cx.listener(move |this, _, _, cx| {
                    let path = target(import_field.read(cx).text());
                    let case = Shared::get(cx).platform.path_case();
                    this.backup.running = true;
                    this.backup.message = None;
                    let tx = import_tx.clone();
                    crate::dialogs::spawn_worker("settings-import", move || {
                        let done = match Settings::import(&path, case) {
                            Ok((settings, dropped)) => Done::Read(Box::new(settings), path, dropped),
                            Err(e) => Done::Failed(e),
                        };
                        let _ = tx.unbounded_send(Msg::Backup(done));
                    });
                    cx.notify();
                })),
            )
        };
        r.add(
            div()
                .flex()
                .items_center()
                .gap(px(m::SETTINGS_SPACE_M))
                .child(text_field(&field, p, window, cx).w(px(360.0)))
                .child(export)
                .child(import),
        );
        if let Some(question) = &self.question {
            let (text, action) = match question {
                Question::Overwrite(path) => (tf!("{} exists already. Replace it?", path.display()), t("Replace file")),
                Question::Replace(_, path, dropped) => {
                    let copy = Shared::get(cx).config_dir.join(BEFORE_IMPORT);
                    let mut text = tf!(
                        "Replace all current settings with the ones from {}? The current settings are kept as {}.",
                        path.display(),
                        copy.display()
                    );
                    if !dropped.is_empty() {
                        text.push(' ');
                        text.push_str(&tf!("This version cannot read: {}.", dropped.join(", ")));
                    }
                    (text, t("Replace settings"))
                }
            };
            let current = settings.clone();
            r.add(help_text(text, p).text_color(p.text));
            r.add(
                div()
                    .flex()
                    .gap(px(m::SETTINGS_SPACE_M))
                    .child(primary_button("backup-yes", action, p).on_click(cx.listener(move |this, _, _, cx| {
                        this.backup.answer(current.clone(), tx.clone(), cx);
                        cx.notify();
                    })))
                    .child(button("backup-no", t("Cancel"), p).on_click(cx.listener(|this, _, _, cx| {
                        this.backup.question = None;
                        cx.notify();
                    }))),
            );
        }
        if let Some((text, error)) = &self.message {
            r.add(help_text(text.clone(), p).text_color(if *error { error_color(p) } else { p.text_secondary }));
        }
    }

    /// Writes `settings` to `path`; an existing file only with `replace` (else the question comes back).
    fn start_export(&mut self, path: PathBuf, replace: bool, settings: Settings, tx: UnboundedSender<Msg>) {
        self.running = true;
        self.message = None;
        crate::dialogs::spawn_worker("settings-export", move || {
            let done = if !replace && path.symlink_metadata().is_ok() {
                Done::Exists(path)
            } else {
                match settings.export(&path) {
                    Ok(()) => Done::Exported(path),
                    Err(e) => Done::Failed(e.to_string()),
                }
            };
            let _ = tx.unbounded_send(Msg::Backup(done));
        });
    }

    /// The user said yes to the open question; `current` are the settings in use.
    fn answer(&mut self, current: Settings, tx: UnboundedSender<Msg>, cx: &mut Context<SettingsDialog>) {
        match self.question.take() {
            Some(Question::Overwrite(path)) => self.start_export(path, true, current, tx),
            Some(Question::Replace(settings, path, _)) => {
                self.running = true;
                let copy = Shared::get(cx).config_dir.join(BEFORE_IMPORT);
                crate::dialogs::spawn_worker("settings-import", move || {
                    // No copy, no import: the current settings would be gone for good.
                    let done = match current.export(&copy) {
                        Ok(()) => Done::Imported(settings, path, copy),
                        Err(e) => Done::Failed(e.to_string()),
                    };
                    let _ = tx.unbounded_send(Msg::Backup(done));
                });
            }
            None => {}
        }
    }

    fn path_field(&mut self, window: &mut Window, cx: &mut Context<SettingsDialog>) -> Entity<TextInput> {
        if let Some((field, _)) = &self.path {
            return field.clone();
        }
        let field = cx.new(|cx| TextInput::new(window, cx).with_placeholder("~/filemar-settings.toml"));
        let home = std::env::home_dir().unwrap_or_default();
        let path = home.join("filemar-settings.toml").to_string_lossy().into_owned();
        field.update(cx, |f, cx| f.set_text(path, cx));
        let sub = cx.subscribe(&field, |_, _, e: &InputEvent, cx| {
            if let InputEvent::Cancel = e {
                cx.emit(super::SettingsEvent::Close);
            }
        });
        self.path = Some((field.clone(), sub));
        field
    }

    /// A worker finished.
    pub fn done(&mut self, done: Done, cx: &mut Context<SettingsDialog>) {
        self.running = false;
        self.message = match done {
            Done::Exported(path) => Some((tf!("Saved to {}", path.display()), false)),
            Done::Exists(path) => {
                self.question = Some(Question::Overwrite(path));
                None
            }
            Done::Read(settings, path, dropped) => {
                self.question = Some(Question::Replace(settings, path, dropped));
                None
            }
            Done::Imported(settings, path, copy) => {
                cx.update_global::<Shared, _>(|s, _| {
                    s.settings = *settings;
                    s.save_settings();
                });
                cx.refresh_windows();
                Some((
                    tf!(
                        "Settings from {} are in use now. The previous ones are in {}.",
                        path.display(),
                        copy.display()
                    ),
                    false,
                ))
            }
            Done::Failed(e) => Some((tf!("That did not work: {}", e), true)),
        };
    }
}

fn target(text: &str) -> PathBuf {
    let path = text.trim();
    match path.strip_prefix("~/") {
        Some(rest) => std::env::home_dir().unwrap_or_default().join(rest),
        None => PathBuf::from(path),
    }
}

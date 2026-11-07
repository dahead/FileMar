//! "Back up settings" (about page): export the settings to a file and replace them with an exported file. Reading
//! and writing run on a worker; the result shows below the buttons.

use super::rows::Rows;
use super::{Msg, SettingsDialog};
use crate::shared::Shared;
use crate::widgets::controls::{error_color, help_text};
use crate::widgets::{InputEvent, TextInput, button, text_field};
use filemar_core::i18n::t;
use filemar_core::settings::Settings;
use filemar_core::tf;
use futures::channel::mpsc::UnboundedSender;
use gpui::{
    AppContext as _, BorrowAppContext as _, Context, Entity, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div, px,
};
use std::path::PathBuf;

pub enum Done {
    Exported(PathBuf),
    Imported(Box<Settings>, PathBuf),
    Failed(String),
}

#[derive(Default)]
pub struct Backup {
    path: Option<(Entity<TextInput>, Subscription)>,
    running: bool,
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
        let (export_tx, import_tx) = (tx.clone(), tx);
        let (export_field, import_field) = (field.clone(), field.clone());
        let settings = settings.clone();
        let export = button("export", t("Export"), p);
        let import = button("import", t("Import"), p);
        let (export, import) = if self.running {
            (
                crate::widgets::controls::disabled_button("export", t("Export"), p),
                crate::widgets::controls::disabled_button("import", t("Import"), p),
            )
        } else {
            (
                export.on_click(cx.listener(move |this, _, _, cx| {
                    let path = target(export_field.read(cx).text());
                    this.backup.running = true;
                    let (settings, tx) = (settings.clone(), export_tx.clone());
                    crate::dialogs::spawn_worker("settings-export", move || {
                        let done = match settings.export(&path) {
                            Ok(()) => Done::Exported(path),
                            Err(e) => Done::Failed(e.to_string()),
                        };
                        let _ = tx.unbounded_send(Msg::Backup(done));
                    });
                    cx.notify();
                })),
                import.on_click(cx.listener(move |this, _, _, cx| {
                    let path = target(import_field.read(cx).text());
                    let case = Shared::get(cx).platform.path_case();
                    this.backup.running = true;
                    let tx = import_tx.clone();
                    crate::dialogs::spawn_worker("settings-import", move || {
                        let done = match Settings::import(&path, case) {
                            Ok(settings) => Done::Imported(Box::new(settings), path),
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
                .gap(px(8.0))
                .child(text_field(&field, p, window, cx).w(px(360.0)))
                .child(export)
                .child(import),
        );
        if let Some((text, error)) = &self.message {
            r.add(help_text(text.clone(), p).text_color(if *error { error_color(p) } else { p.text_secondary }));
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
        self.message = Some(match done {
            Done::Exported(path) => (tf!("Saved to {}", path.display()), false),
            Done::Imported(settings, path) => {
                cx.update_global::<Shared, _>(|s, _| {
                    s.settings = *settings;
                    s.save_settings();
                });
                cx.refresh_windows();
                (tf!("Settings from {} are in use now.", path.display()), false)
            }
            Done::Failed(e) => (tf!("That did not work: {}", e), true),
        });
    }
}

fn target(text: &str) -> PathBuf {
    let path = text.trim();
    match path.strip_prefix("~/") {
        Some(rest) => std::env::home_dir().unwrap_or_default().join(rest),
        None => PathBuf::from(path),
    }
}

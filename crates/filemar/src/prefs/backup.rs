//! "Back up settings" (about page): export the settings to a file and replace them with an exported file. Reading
//! and writing run on a worker; the result shows below the buttons.

use super::rows::Rows;
use crate::app::Shared;
use egui::{RichText, Ui};
use filemar_core::i18n::t;
use filemar_core::settings::Settings;
use filemar_core::tf;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

enum Done {
    Exported(PathBuf),
    Imported(Box<Settings>, PathBuf),
    Failed(String),
}

#[derive(Default)]
pub struct Backup {
    path: String,
    running: Option<Receiver<Done>>,
    /// The last result: text and whether it is an error.
    message: Option<(String, bool)>,
}

impl Backup {
    /// Returns true when imported settings replaced the current ones.
    pub fn ui(&mut self, r: &mut Rows, ui: &mut Ui, shared: &mut Shared) -> bool {
        let changed = self.poll(shared);
        r.section(ui, t("Back up settings"));
        let help =
            t("Exports theme, shortcuts, favorites and all other settings to a file, or replaces them with one.");
        if !r.visible(ui, &[t("Back up settings"), t("Export"), t("Import"), help]) {
            return changed;
        }
        if self.path.is_empty() {
            let home = std::env::home_dir().unwrap_or_default();
            self.path = home.join("filemar-settings.toml").to_string_lossy().into_owned();
        }
        ui.label(RichText::new(help).small().color(r.palette.text_secondary));
        ui.horizontal(|ui| {
            let edit = egui::TextEdit::singleline(&mut self.path).hint_text("~/filemar-settings.toml");
            ui.add(edit.desired_width(360.0));
            let idle = self.running.is_none();
            if ui.add_enabled(idle, egui::Button::new(t("Export"))).clicked() {
                self.export(ui.ctx(), shared);
            }
            if ui.add_enabled(idle, egui::Button::new(t("Import"))).clicked() {
                self.import(ui.ctx(), shared);
            }
        });
        if let Some((text, error)) = &self.message {
            let color = if *error { ui.visuals().error_fg_color } else { r.palette.text_secondary };
            ui.label(RichText::new(text).small().color(color));
        }
        changed
    }

    fn target(&self) -> PathBuf {
        let path = self.path.trim();
        match path.strip_prefix("~/") {
            Some(rest) => std::env::home_dir().unwrap_or_default().join(rest),
            None => PathBuf::from(path),
        }
    }

    fn export(&mut self, ctx: &egui::Context, shared: &Shared) {
        let (path, settings, ctx) = (self.target(), shared.settings.clone(), ctx.clone());
        let (tx, rx) = channel();
        self.running = Some(rx);
        let _ = std::thread::Builder::new().name("settings-export".into()).spawn(move || {
            let done = match settings.export(&path) {
                Ok(()) => Done::Exported(path),
                Err(e) => Done::Failed(e.to_string()),
            };
            let _ = tx.send(done);
            ctx.request_repaint();
        });
    }

    fn import(&mut self, ctx: &egui::Context, shared: &Shared) {
        let (path, case, ctx) = (self.target(), shared.platform.path_case(), ctx.clone());
        let (tx, rx) = channel();
        self.running = Some(rx);
        let _ = std::thread::Builder::new().name("settings-import".into()).spawn(move || {
            let done = match Settings::import(&path, case) {
                Ok(settings) => Done::Imported(Box::new(settings), path),
                Err(e) => Done::Failed(e),
            };
            let _ = tx.send(done);
            ctx.request_repaint();
        });
    }

    fn poll(&mut self, shared: &mut Shared) -> bool {
        let Some(done) = self.running.as_ref().and_then(|rx| rx.try_recv().ok()) else { return false };
        self.running = None;
        match done {
            Done::Exported(path) => {
                self.message = Some((tf!("Saved to {}", path.display()), false));
                false
            }
            Done::Imported(settings, path) => {
                shared.settings = *settings;
                self.message = Some((tf!("Settings from {} are in use now.", path.display()), false));
                true
            }
            Done::Failed(e) => {
                self.message = Some((tf!("That did not work: {}", e), true));
                false
            }
        }
    }
}

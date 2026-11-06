//! "Pinned folders" on the files page: the navigation pane's pinned folders (reorder, remove) and the import of the
//! folders pinned in the system's file manager (Explorer's Quick access, GTK bookmarks), read on a worker.

use super::rows::Rows;
use crate::app::Shared;
use egui::{RichText, Ui};
use filemar_core::history::FolderList;
use filemar_core::i18n::t;
use filemar_core::tf;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

#[derive(Default)]
pub struct PinnedPage {
    running: Option<Receiver<Vec<PathBuf>>>,
    message: Option<String>,
}

impl PinnedPage {
    pub fn ui(&mut self, r: &mut Rows, ui: &mut Ui, shared: &mut Shared) -> bool {
        let mut changed = self.poll(shared);
        let explorer = shared.platform.capabilities().shell_links;
        let import = if explorer { t("Import pinned folders from Explorer") } else { t("Import bookmarks") };
        r.section(ui, t("Pinned folders"));
        let help = t("Shown at the top of the navigation pane.");
        if !r.visible(ui, &[t("Pinned folders"), import, help]) {
            return changed;
        }
        ui.label(RichText::new(help).small().color(r.palette.text_secondary));
        let case = shared.platform.path_case();
        let pinned = &mut shared.settings.pinned_folders;
        let mut action = None;
        for (i, path) in pinned.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.add_enabled(i > 0, egui::Button::new("↑").small()).on_hover_text(t("Move up")).clicked() {
                    action = Some((i, -1));
                }
                let last = i + 1 == pinned.len();
                if ui.add_enabled(!last, egui::Button::new("↓").small()).on_hover_text(t("Move down")).clicked() {
                    action = Some((i, 1));
                }
                if ui.small_button("✕").on_hover_text(t("Unpin from navigation pane")).clicked() {
                    action = Some((i, 0));
                }
                ui.label(path);
            });
        }
        match action {
            Some((i, 0)) => {
                let path = pinned[i].clone();
                changed |= pinned.remove_folder(&path, case);
            }
            Some((i, delta)) => changed |= pinned.move_folder(i, delta),
            None => {}
        }
        let idle = self.running.is_none();
        if ui.add_enabled(idle, egui::Button::new(import)).clicked() {
            let (tx, rx) = channel();
            self.running = Some(rx);
            let (platform, ctx) = (shared.platform, ui.ctx().clone());
            let _ = std::thread::Builder::new().name("import-pins".into()).spawn(move || {
                let _ = tx.send(platform.system_pinned_folders());
                ctx.request_repaint();
            });
        }
        if let Some(text) = &self.message {
            ui.label(RichText::new(text).small().color(r.palette.text_secondary));
        }
        changed
    }

    fn poll(&mut self, shared: &mut Shared) -> bool {
        let Some(found) = self.running.as_ref().and_then(|rx| rx.try_recv().ok()) else { return false };
        self.running = None;
        let case = shared.platform.path_case();
        let added =
            found.iter().filter(|p| shared.settings.pinned_folders.add_folder(&p.to_string_lossy(), case)).count();
        self.message = Some(match (found.len(), added) {
            (0, _) => t("No pinned folders found.").to_owned(),
            (_, 0) => t("All of them are pinned already.").to_owned(),
            (_, n) => tf!("{} folders pinned.", n),
        });
        added > 0
    }
}

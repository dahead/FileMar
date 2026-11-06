//! "Open with …" where the system has no dialog of its own (Linux): the applications that can open the file (from
//! the desktop entries, read on a worker), the default one first and selected; Enter or a double click opens.

use crate::theme::{Palette, metrics as m};
use egui::{RichText, Sense, Ui, vec2};
use filemar_core::i18n::t;
use filemar_core::tf;
use filemar_platform::{AppInfo, ParentWindow, Platform};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

pub struct OpenWith {
    platform: &'static dyn Platform,
    path: PathBuf,
    apps: Option<Vec<AppInfo>>,
    rx: Option<Receiver<Vec<AppInfo>>>,
    selected: usize,
}

impl OpenWith {
    pub fn open(platform: &'static dyn Platform, path: PathBuf, ctx: &egui::Context) -> Self {
        let (tx, rx) = channel();
        let (file, ctx) = (path.clone(), ctx.clone());
        let _ = std::thread::Builder::new().name("open-with".into()).spawn(move || {
            let mut apps = platform.apps_for(&file);
            apps.sort_by_key(|a| (!a.is_default, a.name.to_lowercase()));
            let _ = tx.send(apps);
            ctx.request_repaint();
        });
        Self { platform, path, apps: None, rx: Some(rx), selected: 0 }
    }

    /// Draws the dialog; returns true when it is done (opened or cancelled).
    pub fn ui(&mut self, ui: &mut Ui, p: &Palette) -> bool {
        if let Some(apps) = self.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.apps = Some(apps);
            self.rx = None;
        }
        ui.set_width(m::DIALOG_WIDTH);
        let name = self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        ui.label(RichText::new(tf!("Open “{}” with", name)).size(m::FONT_HEADING).strong());
        ui.add_space(8.0);
        let mut open = None;
        match &self.apps {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(t("Looking for applications …")).color(p.text_secondary));
                });
            }
            Some(apps) if apps.is_empty() => {
                ui.label(RichText::new(t("No application for this file type was found.")).color(p.text_secondary));
            }
            Some(apps) => {
                let (up, down, enter) = ui.input(|i| {
                    (
                        i.key_pressed(egui::Key::ArrowUp),
                        i.key_pressed(egui::Key::ArrowDown),
                        i.key_pressed(egui::Key::Enter),
                    )
                });
                if up {
                    self.selected = self.selected.saturating_sub(1);
                }
                if down {
                    self.selected = (self.selected + 1).min(apps.len() - 1);
                }
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    for (i, app) in apps.iter().enumerate() {
                        let size = vec2(ui.available_width(), m::MENU_ITEM_HEIGHT);
                        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                        let visuals = ui.visuals();
                        if i == self.selected {
                            ui.painter().rect_filled(rect, m::RADIUS_CONTROL, visuals.selection.bg_fill);
                        } else if resp.hovered() {
                            ui.painter().rect_filled(rect, m::RADIUS_CONTROL, visuals.widgets.hovered.weak_bg_fill);
                        }
                        let label = if app.is_default { tf!("{} (default)", app.name) } else { app.name.clone() };
                        let font = egui::TextStyle::Body.resolve(ui.style());
                        let at = rect.left_center() + vec2(10.0, 0.0);
                        ui.painter().text(at, egui::Align2::LEFT_CENTER, label, font, p.text);
                        if resp.clicked() {
                            self.selected = i;
                        }
                        if resp.double_clicked() {
                            open = Some(i);
                        }
                    }
                });
                if enter {
                    open = Some(self.selected);
                }
            }
        }
        ui.add_space(12.0);
        let mut done = false;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(t("Cancel")).clicked() {
                done = true;
            }
            let ready = self.apps.as_ref().is_some_and(|a| !a.is_empty());
            if ui.add_enabled(ready, egui::Button::new(t("Open"))).clicked() {
                open = Some(self.selected);
            }
        });
        if let Some(app) = open.and_then(|i| self.apps.as_ref()?.get(i).cloned()) {
            let (platform, path) = (self.platform, self.path.clone());
            let _ = std::thread::Builder::new().name("open-with".into()).spawn(move || {
                if let Err(e) = platform.open_with(&path, Some(&app), ParentWindow(0)) {
                    eprintln!("cannot open {} with {}: {e}", path.display(), app.name);
                }
            });
            done = true;
        }
        done
    }
}

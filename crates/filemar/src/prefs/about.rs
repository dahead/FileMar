//! About page: version, platform and renderer, where the settings live.

use super::rows::{Rows, label_column};
use crate::app::Shared;
use crate::theme::metrics as m;
use egui::{RichText, Ui};
use filemar_core::i18n::t;
use filemar_platform::ParentWindow;

pub fn ui(r: &mut Rows, ui: &mut Ui, shared: &mut Shared, renderer: &str) -> bool {
    let name = filemar_core::APP_NAME;
    let version = filemar_core::VERSION;
    if r.visible(ui, &[name, version, t("Fast, lightweight file manager")]) {
        ui.label(RichText::new(name).size(m::FONT_HEADING + 6.0).strong());
        ui.label(RichText::new(t("Fast, lightweight file manager")).color(r.palette.text_secondary));
        ui.add_space(12.0);
    }
    r.section(ui, t("Version"));
    let rows = [(t("Version"), version), (t("Platform"), shared.platform.name()), (t("Renderer"), renderer)];
    for (label, value) in rows {
        if r.visible(ui, &[label, value]) {
            ui.horizontal(|ui| {
                label_column(ui, label, m::SETTINGS_LABEL_WIDTH / 2.0, m::MENU_ITEM_HEIGHT);
                ui.label(RichText::new(value).strong());
            });
        }
    }
    r.section(ui, t("Settings folder"));
    let folder = shared.config_dir.to_string_lossy();
    let label = t("Open settings folder");
    if r.visible(ui, &[label, &folder]) {
        ui.label(RichText::new(folder.as_ref()).color(r.palette.text_secondary));
        if ui.button(label).clicked() {
            let dir = shared.config_dir.clone();
            let platform = shared.platform;
            // Opening may start another program: keep it off the UI thread.
            let _ = std::thread::Builder::new().name("open-config".into()).spawn(move || {
                if let Err(e) = platform.open(&dir, ParentWindow(0)) {
                    eprintln!("cannot open {}: {e}", dir.display());
                }
            });
        }
    }
    false
}

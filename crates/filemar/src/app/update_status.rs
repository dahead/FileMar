//! The update's entry in the status bar: shown only while an update is available, downloading or ready; a click
//! opens the updates page of the settings.

use super::{App, Shared};
use crate::theme;
use crate::update::Phase;
use egui::RichText;
use filemar_core::i18n::t;
use filemar_core::tf;

impl App {
    /// Draws the entry (right-to-left layout of the status bar); returns true when it was clicked.
    pub(super) fn update_status(&self, ui: &mut egui::Ui, shared: &Shared) -> bool {
        let text = match &shared.update.state().phase {
            Phase::Available(release) => tf!("Update to {} available", release.version),
            Phase::Downloading { done, total, .. } if *total > 0 => {
                tf!("Downloading update {} %", (*done * 100 / *total).min(100))
            }
            Phase::Downloading { .. } => t("Downloading update …").to_owned(),
            Phase::Ready { .. } => t("Restart to update").to_owned(),
            _ => return false,
        };
        let palette = theme::palette(shared.settings.theme, ui);
        let font = egui::TextStyle::Small.resolve(ui.style());
        let button = egui::Button::new(RichText::new(text).font(font).color(palette.accent)).frame_when_inactive(false);
        let clicked = ui.add(button).on_hover_text(t("Show the update in the settings")).clicked();
        ui.add_space(12.0);
        clicked
    }
}

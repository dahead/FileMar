//! Updates page: automatic checks, the state of the update (check, download with progress, restart) and extra
//! update sources. The work runs in [`crate::update`]; this page only shows it and starts the next step.

use super::rows::Rows;
use crate::app::{Request, Shared};
use crate::theme::metrics as m;
use crate::update::Phase;
use egui::{RichText, Ui, vec2};
use filemar_core::i18n::t;
use filemar_core::tf;
use filemar_core::update::{RELEASES_PAGE, Release};
use filemar_platform::ParentWindow;

pub fn ui(r: &mut Rows, ui: &mut Ui, shared: &mut Shared) -> bool {
    let mut changed = false;
    r.section(ui, t("New versions"));
    changed |= r.toggle(
        ui,
        t("Check for updates automatically"),
        t("20 seconds after the start and every 4 hours. Nothing is downloaded without asking."),
        &mut shared.settings.check_for_updates,
    );
    let texts = [t("Check now"), t("Update now"), t("Version"), t("Skip this version")];
    if r.visible(ui, &texts) {
        ui.add_space(6.0);
        changed |= state_ui(ui, r, shared);
    }

    r.section(ui, t("Update sources"));
    let help = t("filemar looks for new versions on Codeberg. Network folders or web addresses that hold a \
                  filemar-update-….json can be added, separated by semicolons; the newest version of all sources wins.");
    if r.visible(ui, &[t("Update sources"), help]) {
        let edit = egui::TextEdit::multiline(&mut shared.settings.update_url)
            .hint_text("\\\\server\\share\\filemar; https://example.org/filemar/")
            .desired_rows(2)
            .desired_width(m::SETTINGS_LABEL_WIDTH + m::SETTINGS_CHOICE_WIDTH);
        changed |= ui.add(edit).changed();
        ui.label(RichText::new(help).small().color(r.palette.text_secondary));
    }
    changed
}

/// The current state with the buttons for the next step; returns true when the settings changed (skip).
fn state_ui(ui: &mut Ui, r: &Rows, shared: &mut Shared) -> bool {
    let current = filemar_core::VERSION;
    let (phase, checked_at) = {
        let state = shared.update.state();
        (state.phase.clone(), state.checked_at.clone())
    };
    let managed = shared.update.installation().is_none();
    let secondary = r.palette.text_secondary;
    let mut changed = false;
    let mut can_check = true;
    match &phase {
        Phase::Idle => {
            ui.label(tf!("filemar {} – not checked for updates yet.", current));
        }
        Phase::Checking => {
            can_check = false;
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new());
                ui.label(t("Looking for updates …"));
            });
        }
        Phase::UpToDate => {
            ui.label(tf!("filemar {} is up to date.", current));
        }
        Phase::Available(release) => {
            release_ui(ui, release, secondary);
            if managed {
                managed_ui(ui, shared, secondary);
            } else {
                ui.horizontal(|ui| {
                    let button = primary(r, t("Update now")).min_size(vec2(120.0, m::CONTROL_HEIGHT));
                    if ui.add(button).clicked() {
                        shared.update.download();
                    }
                    if ui.button(t("Skip this version")).clicked() {
                        shared.update.skip(&mut shared.settings);
                        changed = true;
                    }
                });
            }
        }
        Phase::Downloading { release, done, total } => {
            can_check = false;
            ui.label(tf!("Downloading filemar {} …", release.version));
            ui.horizontal(|ui| {
                let fraction = if *total > 0 { (*done as f32 / *total as f32).min(1.0) } else { 0.0 };
                let text = tf!("{} of {} MB", mb(*done), mb(*total));
                let bar = egui::ProgressBar::new(fraction).text(text).desired_width(m::SETTINGS_CHOICE_WIDTH * 1.5);
                ui.add(bar);
                if ui.button(t("Cancel")).clicked() {
                    shared.update.cancel();
                }
            });
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }
        Phase::Ready { release, .. } => {
            can_check = false;
            ui.label(RichText::new(tf!("filemar {} is ready to be installed.", release.version)).strong());
            let busy = shared.ops.active_count() > 0;
            ui.horizontal(|ui| {
                let button = primary(r, t("Restart filemar now")).min_size(vec2(160.0, m::CONTROL_HEIGHT));
                if ui.add_enabled(!busy, button).clicked() {
                    shared.requests.push(Request::InstallUpdate);
                }
                let note = if busy {
                    t("Waiting for the file operations to finish.")
                } else {
                    t("Windows and tabs come back after the restart.")
                };
                ui.label(RichText::new(note).small().color(secondary));
            });
        }
        Phase::Failed { message, release } => {
            ui.label(RichText::new(message).color(ui.visuals().error_fg_color));
            if release.is_some() && !managed && ui.button(t("Try again")).clicked() {
                shared.update.download();
            }
        }
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if ui.add_enabled(can_check, egui::Button::new(t("Check now"))).clicked() {
            shared.update.check_now();
        }
        if let Some(at) = checked_at {
            ui.label(RichText::new(tf!("Last checked at {}", at)).small().color(secondary));
        }
    });
    changed
}

fn release_ui(ui: &mut Ui, release: &Release, secondary: egui::Color32) {
    ui.label(RichText::new(tf!("filemar {} is available", release.version)).strong());
    let mut details = tf!("Installed: {}", filemar_core::VERSION);
    if !release.date.is_empty() {
        details.push_str(" · ");
        details.push_str(&tf!("released {}", release.date));
    }
    ui.label(RichText::new(details).small().color(secondary));
    if !release.notes.trim().is_empty() {
        ui.add_space(2.0);
        ui.label(release.notes.trim());
    }
    ui.add_space(4.0);
}

/// Installed by a package manager: filemar only points to the new version.
fn managed_ui(ui: &mut Ui, shared: &Shared, secondary: egui::Color32) {
    ui.label(
        RichText::new(t("This copy of filemar was installed by a package manager, which also updates it."))
            .small()
            .color(secondary),
    );
    if ui.button(t("Open download page")).clicked() {
        let platform = shared.platform;
        let _ = std::thread::Builder::new().name("open-releases".into()).spawn(move || {
            if let Err(e) = platform.open(std::path::Path::new(RELEASES_PAGE), ParentWindow(0)) {
                eprintln!("cannot open {RELEASES_PAGE}: {e}");
            }
        });
    }
}

/// The page's main action: an accent-filled button.
fn primary<'a>(r: &Rows, text: &'a str) -> egui::Button<'a> {
    let on_accent = if r.palette.dark { egui::Color32::BLACK } else { egui::Color32::WHITE };
    egui::Button::new(RichText::new(text).color(on_accent)).fill(r.palette.accent)
}

fn mb(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / (1024.0 * 1024.0))
}

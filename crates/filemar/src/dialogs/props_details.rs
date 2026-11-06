//! The details part of the properties dialog for one item: owner and group, Unix permissions (changeable with
//! check boxes), the Windows access list, the version resource and the Authenticode signature.

use crate::theme::Palette;
use egui::{Color32, RichText, Ui};
use filemar_core::i18n::t;
use filemar_platform::{FileDetails, Signature};

const GOOD: Color32 = Color32::from_rgb(0x3C, 0xA0, 0x5A);

/// Draws the details; returns new permission bits when the user changed one.
pub(super) fn ui(ui: &mut Ui, details: &FileDetails, error: Option<&str>, p: &Palette) -> Option<u32> {
    let mut new_mode = None;
    let has_rows = details.owner.is_some() || !details.version.is_empty() || details.signature.is_some();
    if has_rows {
        ui.add_space(12.0);
        ui.separator();
        egui::Grid::new("props_details")
            .num_columns(2)
            .min_col_width(crate::theme::metrics::PROPERTIES_LABEL_WIDTH)
            .spacing([16.0, 6.0])
            .show(ui, |ui| {
                let row = |ui: &mut Ui, label: &str, value: RichText| {
                    ui.label(RichText::new(label).color(p.text_secondary));
                    ui.add(egui::Label::new(value).selectable(true).truncate());
                    ui.end_row();
                };
                if let Some(owner) = &details.owner {
                    row(ui, t("Owner"), RichText::new(owner));
                }
                if let Some(group) = &details.group {
                    row(ui, t("Group"), RichText::new(group));
                }
                for (label, value) in &details.version {
                    row(ui, t(label), RichText::new(value));
                }
                match &details.signature {
                    Some(Signature::Valid(signer)) if signer.is_empty() => {
                        row(ui, t("Signature"), RichText::new(t("Valid")).color(GOOD))
                    }
                    Some(Signature::Valid(signer)) => {
                        row(
                            ui,
                            t("Signature"),
                            RichText::new(filemar_core::tf!("Valid – signed by {}", signer)).color(GOOD),
                        );
                    }
                    Some(Signature::Unsigned) => {
                        row(ui, t("Signature"), RichText::new(t("Not signed")).color(p.text_secondary))
                    }
                    Some(Signature::Invalid(reason)) => {
                        let text = filemar_core::tf!("Not valid: {}", reason.trim());
                        row(ui, t("Signature"), RichText::new(text).color(ui.visuals().error_fg_color));
                    }
                    None => {}
                }
            });
    }
    if let Some(mode) = details.mode {
        ui.add_space(12.0);
        ui.label(RichText::new(t("Permissions")).color(p.text_secondary));
        new_mode = permissions(ui, mode, p);
        if let Some(e) = error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
    }
    if !details.access.is_empty() {
        ui.add_space(12.0);
        ui.label(RichText::new(t("Access")).color(p.text_secondary));
        egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
            egui::Grid::new("props_access").num_columns(3).spacing([16.0, 4.0]).show(ui, |ui| {
                for entry in &details.access {
                    ui.add(egui::Label::new(&entry.account).truncate());
                    let rights = RichText::new(t(entry.rights));
                    if entry.allow {
                        ui.label(rights);
                    } else {
                        ui.label(rights.color(ui.visuals().error_fg_color)).on_hover_text(t("Denied"));
                    }
                    let note = match (entry.allow, entry.inherited) {
                        (false, _) => t("deny"),
                        (true, true) => t("inherited"),
                        (true, false) => "",
                    };
                    ui.label(RichText::new(note).small().color(p.text_secondary));
                    ui.end_row();
                }
            });
        });
    }
    new_mode
}

/// Read / write / execute check boxes for owner, group and others, with `rwxr-xr-x (755)` below.
fn permissions(ui: &mut Ui, mode: u32, p: &Palette) -> Option<u32> {
    let mut changed = None;
    egui::Grid::new("props_mode").num_columns(4).spacing([20.0, 4.0]).show(ui, |ui| {
        ui.label("");
        for head in [t("Read"), t("Write"), t("Execute")] {
            ui.label(RichText::new(head).small().color(p.text_secondary));
        }
        ui.end_row();
        for (who, shift) in [(t("Owner"), 6), (t("Group"), 3), (t("Others"), 0)] {
            ui.label(who);
            for bit in [4u32, 2, 1] {
                let mask = bit << shift;
                let mut on = mode & mask != 0;
                if ui.checkbox(&mut on, "").changed() {
                    changed = Some(if on { mode | mask } else { mode & !mask });
                }
            }
            ui.end_row();
        }
    });
    let mut text = String::with_capacity(16);
    for shift in [6, 3, 0] {
        for (bit, c) in [(4, 'r'), (2, 'w'), (1, 'x')] {
            text.push(if mode & (bit << shift) != 0 { c } else { '-' });
        }
    }
    text.push_str(&format!("  ({:o})", mode & 0o7777));
    ui.label(RichText::new(text).monospace().color(p.text_secondary));
    changed
}

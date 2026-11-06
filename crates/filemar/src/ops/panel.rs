//! The "File operations" panel: a floating window inside the app window (so it always stays in front of the file
//! list) with the overall progress at the top and one card per operation below. Closing it never stops anything;
//! it opens again from the status bar, Edit → Show file operations, by itself after 1.5 s, or for a conflict.

use super::{Operations, card};
use crate::theme::{Palette, metrics as m};
use egui::{Align2, Frame, Margin, RichText, vec2};
use filemar_core::i18n::t;

/// What a card asks for (applied after drawing, when the task list is no longer borrowed).
pub enum PanelAction {
    Remove(u64),
}

pub fn show_panel(ctx: &egui::Context, open: &mut bool, ops: &mut Operations, palette: &Palette, reduced_motion: bool) {
    if !*open {
        return;
    }
    let area = ctx.content_rect();
    let frame = Frame::window(&ctx.global_style())
        .fill(palette.popup)
        .corner_radius(m::RADIUS_OVERLAY)
        .inner_margin(Margin::same(0));
    let mut actions = Vec::new();
    let mut still_open = true;
    egui::Window::new(t("File operations"))
        .id(egui::Id::unique("file_operations"))
        .open(&mut still_open)
        .collapsible(false)
        .resizable(true)
        .frame(frame)
        .pivot(Align2::RIGHT_BOTTOM)
        .default_pos(area.right_bottom() - vec2(16.0, m::STATUS_BAR_HEIGHT + 12.0))
        .default_size(vec2(m::OPS_PANEL_WIDTH, m::OPS_PANEL_HEIGHT))
        .min_width(m::OPS_PANEL_MIN_WIDTH)
        .constrain(true)
        .show(ctx, |ui| {
            header(ui, ops, palette, reduced_motion);
            ui.separator();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                Frame::NONE.inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                    if ops.tasks.is_empty() {
                        ui.label(RichText::new(t("No file operations")).color(palette.text_secondary));
                    }
                    // Newest first: what the user just started is at the top.
                    for task in ops.tasks.iter_mut().rev() {
                        card::show(ui, task, palette, reduced_motion, &mut actions);
                    }
                });
            });
        });
    *open = still_open;
    for action in actions {
        match action {
            PanelAction::Remove(id) => ops.remove(id),
        }
    }
}

fn header(ui: &mut egui::Ui, ops: &mut Operations, palette: &Palette, reduced_motion: bool) {
    Frame::NONE.inner_margin(Margin::symmetric(12, 10)).show(ui, |ui| {
        let active = ops.active_count();
        // One row of fixed height: a bare right-to-left layout would take (and center in) the whole height.
        let row = vec2(ui.available_width(), m::CONTROL_HEIGHT);
        ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if active > 0 {
                if ui.button(t("Cancel all")).clicked() {
                    ops.cancel_all();
                }
                let all_paused = ops.active().all(|t| t.is_paused() || t.conflict.is_some());
                if ui.button(if all_paused { t("Resume all") } else { t("Pause all") }).clicked() {
                    ops.pause_or_resume_all();
                }
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let summary = RichText::new(ops.summary()).strong().size(m::FONT_BODY + 1.0);
                ui.add(egui::Label::new(summary).truncate());
            });
        });
        if active > 0 {
            ui.add_space(6.0);
            let indeterminate = ops.is_indeterminate();
            card::progress_bar(
                ui,
                egui::Id::unique("ops_total"),
                ops.fraction(),
                indeterminate,
                6.0,
                palette,
                reduced_motion,
            );
        }
        let errors = ops.error_count() > 0;
        let finished = ops.tasks.iter().any(|t| t.is_finished());
        if errors || finished {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if errors
                    && ui.button(t("Copy all errors")).on_hover_text(t("Copy every error to the clipboard")).clicked()
                {
                    ui.ctx().copy_text(ops.all_errors_text());
                }
                if finished && ui.button(t("Remove finished")).clicked() {
                    ops.remove_finished();
                }
            });
        }
    });
}

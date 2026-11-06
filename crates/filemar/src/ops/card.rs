//! One operation in the panel: title, source/target, progress bar, state and numbers, the current item, a pending
//! conflict (both files side by side, decided right here) and the errors (selectable and copyable).

use super::panel::PanelAction;
use super::task::{Compare, Task};
use crate::list::format;
use crate::theme::{self, Palette, metrics as m};
use egui::{Button, Color32, Frame, Margin, RichText, Sense, TextEdit, Ui, vec2};
use filemar_core::file_ops::{Phase, Resolution};
use filemar_core::i18n::t;
use filemar_core::listing::ItemMeta;
use filemar_core::tf;
use std::fmt::Write;
use std::path::Path;

pub fn show(ui: &mut Ui, task: &mut Task, palette: &Palette, reduced_motion: bool, actions: &mut Vec<PanelAction>) {
    let frame = Frame::NONE
        .fill(palette.content)
        .stroke(egui::Stroke::new(1.0, palette.divider))
        .corner_radius(m::RADIUS_OVERLAY)
        .inner_margin(Margin::symmetric(12, 10));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        // Buttons first (right to left), the title takes the rest and is cut off with an ellipsis.
        // A row of fixed height: a bare right-to-left layout would take (and center in) all the height left.
        let row = egui::vec2(ui.available_width(), m::CONTROL_HEIGHT - 4.0);
        ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
            buttons(ui, task, actions);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let title = RichText::new(task.title()).strong().color(palette.text);
                ui.add(egui::Label::new(title).truncate());
            });
        });
        ui.add(egui::Label::new(RichText::new(&task.detail).small().color(palette.text_secondary)).truncate());
        if !task.is_finished() {
            ui.add_space(6.0);
            let indeterminate = task.snapshot.phase == Phase::Scanning;
            let id = egui::Id::unique(("ops_task", task.id));
            progress_bar(ui, id, task.snapshot.fraction(), indeterminate, 4.0, palette, reduced_motion);
            ui.add_space(4.0);
        }
        state_line(ui, task, palette);
        if !task.is_finished() && !task.snapshot.current.as_os_str().is_empty() {
            let current = task.snapshot.current.to_string_lossy();
            ui.add(egui::Label::new(RichText::new(current).small().color(palette.text_tertiary)).truncate());
        }
        if task.conflict.is_some() {
            ui.add_space(8.0);
            conflict(ui, task, palette);
        }
        if task.error_count() > 0 {
            ui.add_space(6.0);
            errors(ui, task, palette);
        }
    });
    ui.add_space(8.0);
}

fn buttons(ui: &mut Ui, task: &mut Task, actions: &mut Vec<PanelAction>) {
    if task.is_finished() {
        if ui.button(t("Remove")).on_hover_text(t("Remove from the list")).clicked() {
            actions.push(PanelAction::Remove(task.id));
        }
        return;
    }
    if ui.button(t("Cancel")).on_hover_text(t("Stop this operation; what is done stays done")).clicked() {
        task.cancel();
    }
    let paused = task.is_paused();
    let pause = ui.add_enabled(task.conflict.is_none(), Button::new(if paused { t("Resume") } else { t("Pause") }));
    if pause.clicked() {
        task.toggle_pause();
    }
}

/// "Copying · 1.2 GB of 3.4 GB · 120 of 300 items · 45 MB/s · 1 min left", or the final state.
fn state_line(ui: &mut Ui, task: &Task, palette: &Palette) {
    let s = &task.snapshot;
    let (state, color) = if let Some(outcome) = &task.outcome {
        match (outcome.cancelled, outcome.errors.len()) {
            (true, _) => (t("Cancelled"), palette.text_secondary),
            (false, 0) => (t("Done"), success(palette)),
            (false, _) => (t("Done with errors"), ui.visuals().error_fg_color),
        }
    } else if task.conflict.is_some() {
        (t("Waiting for your decision"), ui.visuals().warn_fg_color)
    } else if task.is_paused() {
        (t("Paused"), ui.visuals().warn_fg_color)
    } else if s.phase == Phase::Scanning {
        (t("Counting items …"), palette.text_secondary)
    } else {
        ("", palette.text)
    };
    let mut text = String::new();
    let mut a = String::new();
    if s.total_bytes > 0 {
        format::size_human(s.done_bytes.min(s.total_bytes), &mut a);
        text.push_str(&a);
        text.push_str(t(" of "));
        format::size_human(s.total_bytes, &mut a);
        text.push_str(&a);
    }
    if s.total_items > 0 {
        if !text.is_empty() {
            text.push_str("  ·  ");
        }
        let (mut done, mut total) = (String::new(), String::new());
        format::thousands(s.done_items.min(s.total_items), &mut done);
        format::thousands(s.total_items, &mut total);
        text.push_str(&filemar_core::tf!("{} of {} items", done, total));
    }
    if let Some(rate) = task.rate() {
        format::size_human(rate as u64, &mut a);
        let _ = write!(text, "  ·  {a}/s");
        let left = s.total_bytes.saturating_sub(s.done_bytes) as f64 / rate;
        if left >= 1.0 {
            text.push_str(&tf!("  ·  {} left", duration(left)));
        }
    }
    ui.horizontal(|ui| {
        if !state.is_empty() {
            ui.label(RichText::new(state).strong().color(color));
        }
        ui.add(egui::Label::new(RichText::new(text).color(palette.text_secondary)).truncate());
    });
}

fn duration(secs: f64) -> String {
    let secs = secs.round() as u64;
    match secs {
        0..60 => format!("{secs} s"),
        60..3600 => format!("{} min", secs.div_ceil(60)),
        _ => format!("{} h {} min", secs / 3600, (secs % 3600) / 60),
    }
}

fn success(palette: &Palette) -> Color32 {
    // Fluent "success" foreground for light and dark surfaces.
    if palette.dark { Color32::from_rgb(0x6C, 0xCB, 0x5F) } else { Color32::from_rgb(0x0F, 0x7B, 0x0F) }
}

/// The conflict: what is new and what exists, side by side, the same-size hint with a content comparison, and the
/// decision buttons.
fn conflict(ui: &mut Ui, task: &mut Task, palette: &Palette) {
    let warn = ui.visuals().warn_fg_color;
    let Some(pending) = task.conflict.as_mut() else { return };
    let c = pending.conflict.clone();
    let name = c.target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let folder = c.target.parent().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned());
    let mut decision = None;
    Frame::NONE
        .fill(theme::mix(palette.content, warn, 0.12))
        .corner_radius(m::RADIUS_CONTROL)
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let title = match &folder {
                Some(f) => tf!("“{}” already exists in “{}”", name, f),
                None => tf!("“{}” already exists", name),
            };
            ui.add(egui::Label::new(RichText::new(title).strong()).wrap());
            ui.add_space(6.0);
            let (src, dst) = (c.source_meta, c.target_meta);
            ui.columns(2, |cols| {
                side(&mut cols[0], t("New (source)"), &c.source, src, dst, palette);
                side(&mut cols[1], t("Existing (target)"), &c.target, dst, src, palette);
            });
            if c.same_size() {
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    let same = if src.modified == dst.modified { t("Same size and date") } else { t("Same size") };
                    ui.label(RichText::new(same).strong());
                    match &pending.compare {
                        Compare::None => {
                            let hint = t("Compare both files byte by byte");
                            if ui.button(t("Compare contents")).on_hover_text(hint).clicked() {
                                pending.start_compare(ui.ctx());
                            }
                        }
                        Compare::Running(..) => {
                            ui.spinner();
                            ui.label(RichText::new(t("Comparing …")).color(palette.text_secondary));
                        }
                        Compare::Done(Ok(true)) => {
                            ui.label(RichText::new(t("Identical content")).strong().color(success(palette)));
                        }
                        Compare::Done(Ok(false)) => {
                            let red = ui.visuals().error_fg_color;
                            ui.label(RichText::new(t("Different content")).strong().color(red));
                        }
                        Compare::Done(Err(e)) => {
                            ui.label(RichText::new(tf!("Cannot compare: {}", e)).color(palette.text_secondary));
                        }
                    }
                });
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                let on_accent = if palette.dark { Color32::BLACK } else { Color32::WHITE };
                let replace = Button::new(RichText::new(t("Replace")).color(on_accent)).fill(palette.accent);
                if ui.add(replace).on_hover_text(t("Overwrite the existing file")).clicked() {
                    decision = Some(Resolution::Replace);
                }
                if ui.button(t("Skip")).on_hover_text(t("Keep the existing file, do not copy this one")).clicked() {
                    decision = Some(Resolution::Skip);
                }
                let both = t("Keep the existing file and save the new one with a number added, like “name (2).ext”");
                if ui.button(t("Keep both")).on_hover_text(both).clicked() {
                    decision = Some(Resolution::KeepBoth);
                }
                ui.add_space(8.0);
                ui.checkbox(&mut pending.for_all, t("Apply to all remaining conflicts"));
            });
        });
    if let Some(resolution) = decision {
        task.decide(resolution);
    }
}

/// One side of a conflict: label, folder, size and date; "larger" / "newer" mark the side that is.
fn side(ui: &mut Ui, label: &str, path: &Path, meta: ItemMeta, other: ItemMeta, palette: &Palette) {
    ui.label(RichText::new(label).strong().small());
    let folder = path.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    ui.add(egui::Label::new(RichText::new(&folder).small().color(palette.text_tertiary)).truncate())
        .on_hover_text(path.to_string_lossy());
    let mut text = String::new();
    format::size_human(meta.size, &mut text);
    let mut bytes = String::new();
    format::thousands(meta.size, &mut bytes);
    ui.horizontal(|ui| {
        ui.label(RichText::new(&text).color(palette.text_secondary)).on_hover_text(tf!("{} bytes", bytes));
        if meta.size > other.size {
            ui.label(RichText::new(t("larger")).strong().color(palette.accent));
        }
    });
    format::date(meta.modified, &mut text);
    ui.horizontal(|ui| {
        ui.label(RichText::new(&text).color(palette.text_secondary));
        if meta.modified > other.modified {
            ui.label(RichText::new(t("newer")).strong().color(palette.accent));
        }
    });
}

fn errors(ui: &mut Ui, task: &mut Task, palette: &Palette) {
    let n = task.error_count();
    ui.horizontal(|ui| {
        let label = match (task.errors_open, n) {
            (true, _) => t("Hide errors").to_owned(),
            (false, 1) => t("Show 1 error").to_owned(),
            (false, n) => tf!("Show {} errors", n),
        };
        let red = ui.visuals().error_fg_color;
        if ui.add(Button::new(RichText::new(label).color(red)).frame(false)).clicked() {
            task.errors_open = !task.errors_open;
        }
        if ui.button(t("Copy")).on_hover_text(t("Copy the errors to the clipboard")).clicked() {
            ui.ctx().copy_text(format!("{}\n{}", task.title(), task.errors_text));
        }
    });
    if task.errors_open {
        egui::ScrollArea::both().max_height(m::OPS_ERRORS_HEIGHT).show(ui, |ui| {
            let mut text = task.errors_text.as_str();
            let edit = TextEdit::multiline(&mut text)
                .font(egui::TextStyle::Monospace)
                .text_color(palette.text_secondary)
                .desired_width(f32::INFINITY);
            ui.add(edit);
        });
    }
}

/// A thin progress bar that glides to the reported value and never jumps; unknown progress shows a calm moving
/// segment (a static track with reduced motion).
pub fn progress_bar(
    ui: &mut Ui,
    id: egui::Id,
    fraction: f32,
    indeterminate: bool,
    height: f32,
    palette: &Palette,
    reduced_motion: bool,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let painter = ui.painter_at(rect);
    let radius = (height / 2.0) as u8;
    painter.rect_filled(rect, radius, palette.divider);
    if indeterminate {
        if reduced_motion {
            return;
        }
        let t = (ui.input(|i| i.time) / 1.6).fract() as f32;
        let w = rect.width() * 0.3;
        let x = rect.left() - w + t * (rect.width() + w);
        let seg = egui::Rect::from_min_size(egui::pos2(x, rect.top()), vec2(w, height));
        painter.rect_filled(seg, radius, palette.accent);
        ui.ctx().request_repaint();
        return;
    }
    let shown = if reduced_motion { fraction } else { ui.ctx().animate_value_with_time(id, fraction, m::MOTION_MOVE) };
    let mut fill = rect;
    fill.set_width(rect.width() * shown.clamp(0.0, 1.0));
    painter.rect_filled(fill, radius, palette.accent);
}

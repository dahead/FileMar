//! "Name this group": asked when a tab group is created and from "Rename group …" – the name (with the field
//! focused, Enter confirms) and the group color in one step.

use crate::tabs::menu::rgb;
use crate::theme::{Palette, metrics as m};
use egui::{RichText, Sense, Stroke, Ui, vec2};
use filemar_core::folder_colors::{PALETTE, Rgb};
use filemar_core::i18n::t;

pub struct GroupName {
    pub group: String,
    pub name: String,
    pub color: Rgb,
    /// The group was just created (the title says so; cancelling keeps it unnamed).
    pub new: bool,
    focused: bool,
}

pub enum GroupNameAnswer {
    Cancel,
    Done { group: String, name: String, color: Rgb },
}

impl GroupName {
    pub fn new(group: String, name: String, color: Rgb, new: bool) -> Self {
        Self { group, name, color, new, focused: false }
    }

    pub fn ui(&mut self, ui: &mut Ui, p: &Palette) -> Option<GroupNameAnswer> {
        ui.set_width(m::CONFIRM_WIDTH);
        ui.heading(if self.new { t("Name the new group") } else { t("Rename group") });
        ui.add_space(12.0);
        ui.label(t("Name"));
        let edit = egui::TextEdit::singleline(&mut self.name)
            .hint_text(t("e.g. Work"))
            .desired_width(f32::INFINITY)
            .min_size(vec2(0.0, m::CONTROL_HEIGHT));
        let resp = ui.add(edit);
        if !self.focused {
            resp.request_focus();
            self.focused = true;
        }
        ui.add_space(12.0);
        ui.label(t("Color"));
        ui.horizontal_wrapped(|ui| {
            for (color_name, color) in PALETTE {
                let (rect, swatch) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                ui.painter().circle_filled(rect.center(), 10.0, rgb(color));
                if self.color == color {
                    ui.painter().circle_stroke(rect.center(), 13.0, Stroke::new(2.0, p.text));
                } else if swatch.hovered() {
                    ui.painter().circle_stroke(rect.center(), 13.0, Stroke::new(1.0, p.text_tertiary));
                }
                if swatch.on_hover_text(t(color_name)).clicked() {
                    self.color = color;
                }
            }
        });
        ui.add_space(20.0);
        let (enter, escape) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
        let mut answer = None;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let cancel = egui::Button::new(t("Cancel")).min_size(vec2(96.0, m::CONTROL_HEIGHT));
            if ui.add(cancel).clicked() || escape {
                answer = Some(GroupNameAnswer::Cancel);
            }
            let label = if self.new { t("Create group") } else { t("Save") };
            let save = egui::Button::new(RichText::new(label).strong())
                .fill(ui.visuals().selection.bg_fill)
                .min_size(vec2(96.0, m::CONTROL_HEIGHT));
            if ui.add(save).clicked() || enter {
                let (group, name, color) = (self.group.clone(), self.name.trim().to_owned(), self.color);
                answer = Some(GroupNameAnswer::Done { group, name, color });
            }
        });
        answer
    }
}

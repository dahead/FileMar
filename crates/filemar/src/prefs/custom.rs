//! Custom commands page: the user's own programs and scripts for the selection or the current folder (Tools menu,
//! context menu, command palette): "Add command" first, then one row per command that opens its details; deleting
//! can be undone. A short description and the placeholders follow below the list.

use super::rows::{Rows, label_column};
use crate::app::Shared;
use crate::theme::metrics as m;
use egui::{RichText, Ui};
use filemar_core::custom_commands::{CommandTarget, CustomCommand};
use filemar_core::i18n::t;

#[derive(Default)]
pub struct CustomPage {
    /// The command whose details are shown.
    expanded: Option<usize>,
    /// The last deleted command and where it was (offered for undo).
    deleted: Option<(usize, CustomCommand)>,
}

/// Placeholders of the arguments, each with what it stands for (shown as chips with a tooltip).
const PLACEHOLDERS: [(&str, &str); 6] = [
    ("{path}", "The first selected item (the folder if nothing is selected)"),
    ("{paths}", "All selected items"),
    ("{name}", "Name of the first selected item"),
    ("{nameNoExt}", "Name without extension"),
    ("{ext}", "Extension"),
    ("{folder}", "The current folder"),
];

impl CustomPage {
    /// Returns true when the settings changed.
    pub fn ui(&mut self, r: &mut Rows, ui: &mut Ui, shared: &mut Shared) -> bool {
        r.section(ui, t("Custom commands"));
        let mut changed = false;
        let run_as_admin = shared.platform.capabilities().run_as_admin;
        let commands = &mut shared.settings.custom_commands;
        // The list comes first: adding is the main action, so the button leads.
        if !r.searching() {
            ui.horizontal(|ui| {
                let add = egui::Button::new(RichText::new(format!("+  {}", t("Add command"))).strong())
                    .fill(ui.visuals().selection.bg_fill)
                    .min_size(egui::vec2(0.0, m::CONTROL_HEIGHT));
                if ui.add(add).clicked() {
                    commands.push(CustomCommand { name: t("New command").to_owned(), ..Default::default() });
                    self.expanded = Some(commands.len() - 1);
                    changed = true;
                }
                if let Some((_, deleted)) = &self.deleted {
                    let text = filemar_core::tf!("“{}” deleted.", deleted.name);
                    ui.label(RichText::new(text).color(r.palette.text_secondary));
                    if ui.link(t("Undo")).clicked()
                        && let Some((at, command)) = self.deleted.take()
                    {
                        commands.insert(at.min(commands.len()), command);
                        changed = true;
                    }
                }
            });
            ui.add_space(8.0);
            if commands.is_empty() {
                ui.label(RichText::new(t("No custom commands yet.")).color(r.palette.text_secondary));
            }
        }
        let mut remove = None;
        let mut swap = None;
        let count = commands.len();
        for (i, command) in commands.iter_mut().enumerate() {
            if !r.visible(ui, &[&command.name, &command.program, t("Custom commands")]) {
                continue;
            }
            let open = self.expanded == Some(i);
            let action = row(ui, r, command, i, count, open);
            match action {
                Some(RowAction::Toggle) => self.expanded = if open { None } else { Some(i) },
                Some(RowAction::Delete) => remove = Some(i),
                Some(RowAction::Swap(a, b)) => swap = Some((a, b)),
                None => {}
            }
            if open {
                egui::Frame::NONE.inner_margin(egui::Margin { left: 28, right: 8, top: 4, bottom: 10 }).show(
                    ui,
                    |ui| {
                        changed |= details(ui, command, run_as_admin);
                    },
                );
            }
        }
        if let Some(i) = remove {
            self.deleted = Some((i, commands.remove(i)));
            self.expanded = None;
            changed = true;
        }
        if let Some((a, b)) = swap {
            commands.swap(a, b);
            self.expanded = self.expanded.map(|e| {
                if e == a {
                    b
                } else if e == b {
                    a
                } else {
                    e
                }
            });
            changed = true;
        }
        if r.visible(ui, &[t("Custom commands"), t("Placeholders")]) {
            ui.add_space(12.0);
            r.help(ui, t("Programs and scripts for the selection or the current folder: in Tools, the context menu and the command palette."));
            ui.horizontal_wrapped(|ui| {
                ui.add_space(m::SETTINGS_HELP_INDENT);
                ui.label(RichText::new(t("Placeholders")).small().color(r.palette.text_secondary));
                for (code, meaning) in PLACEHOLDERS {
                    let chip = RichText::new(code).small().monospace().background_color(ui.visuals().faint_bg_color);
                    ui.label(chip).on_hover_text(t(meaning));
                }
            });
            r.help(ui, t("Paths need no quotes; environment variables are expanded."));
        }
        changed
    }
}

enum RowAction {
    Toggle,
    Delete,
    Swap(usize, usize),
}

/// One command as a list row: name and program, order and delete buttons; a click opens its details.
fn row(ui: &mut Ui, r: &Rows, c: &CustomCommand, i: usize, count: usize, open: bool) -> Option<RowAction> {
    let mut action = None;
    let height = m::CONTROL_HEIGHT + 8.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), egui::Sense::click());
    let fill =
        if open || resp.hovered() { ui.visuals().widgets.hovered.weak_bg_fill } else { egui::Color32::TRANSPARENT };
    ui.painter().rect_filled(rect, m::RADIUS_CONTROL, fill);
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(egui::vec2(8.0, 0.0))));
    inner.horizontal_centered(|ui| {
        ui.label(RichText::new(if open { "▾" } else { "▸" }).color(r.palette.text_secondary));
        let name = if c.name.trim().is_empty() { t("New command") } else { c.name.as_str() };
        ui.label(RichText::new(name).strong());
        ui.add_space(12.0);
        let program = if c.program.is_empty() { t("No program yet") } else { c.program.as_str() };
        ui.add(egui::Label::new(RichText::new(program).small().color(r.palette.text_secondary)).truncate());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button(t("Delete")).clicked() {
                action = Some(RowAction::Delete);
            }
            if ui.add_enabled(i + 1 < count, egui::Button::new("↓").small()).on_hover_text(t("Move down")).clicked() {
                action = Some(RowAction::Swap(i, i + 1));
            }
            if ui.add_enabled(i > 0, egui::Button::new("↑").small()).on_hover_text(t("Move up")).clicked() {
                action = Some(RowAction::Swap(i - 1, i));
            }
        });
    });
    if action.is_none() && resp.clicked() {
        action = Some(RowAction::Toggle);
    }
    action
}

/// The fields of one command; returns true when one changed.
fn details(ui: &mut Ui, c: &mut CustomCommand, run_as_admin: bool) -> bool {
    let mut changed = false;
    let mut field = |ui: &mut Ui, label: &str, value: &mut String, hint: &str| {
        ui.horizontal(|ui| {
            label_column(ui, label, m::SETTINGS_LABEL_WIDTH, m::CONTROL_HEIGHT);
            let edit = egui::TextEdit::singleline(value).hint_text(hint).desired_width(f32::INFINITY);
            changed |= ui.add(edit).changed();
        });
    };
    field(ui, t("Name"), &mut c.name, t("e.g. Open in VS Code"));
    field(ui, t("Program"), &mut c.program, t("e.g. code, or the full path of a program or script"));
    field(ui, t("Arguments"), &mut c.arguments, "{paths}");
    field(ui, t("Working folder"), &mut c.working_dir, t("The current folder"));
    field(ui, t("File types"), &mut c.extensions, t("e.g. .jpg; .png (empty: all)"));
    ui.horizontal(|ui| {
        label_column(ui, t("Applies to"), m::SETTINGS_LABEL_WIDTH, m::CONTROL_HEIGHT);
        let targets = [
            (CommandTarget::FilesAndFolders, t("Files and folders")),
            (CommandTarget::Files, t("Files")),
            (CommandTarget::Folders, t("Folders")),
        ];
        for (target, label) in targets {
            changed |= ui.radio_value(&mut c.target, target, label).changed();
        }
    });
    changed |= ui.checkbox(&mut c.in_context_menu, t("Show in the context menu")).changed();
    changed |= ui.checkbox(&mut c.on_toolbar, t("Show as a button in the command bar")).changed();
    changed |= ui.checkbox(&mut c.per_item, t("Start once per selected item")).changed();
    if run_as_admin {
        changed |= ui.checkbox(&mut c.run_as_admin, t("Run as administrator")).changed();
    }
    changed
}

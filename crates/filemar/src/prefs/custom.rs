//! Custom commands page: the user's own programs and scripts for the selection or the current folder (Tools menu,
//! context menu, command palette). One expandable card per command; deleting can be undone.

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

const PLACEHOLDERS: &str = "Placeholders: {path} first selected item (the folder if nothing is selected) · {paths} all \
selected items · {name} · {nameNoExt} · {ext} · {folder} the current folder. Paths need no quotes. Environment \
variables are expanded.";

impl CustomPage {
    /// Returns true when the settings changed.
    pub fn ui(&mut self, r: &mut Rows, ui: &mut Ui, shared: &mut Shared) -> bool {
        r.section(ui, t("Custom commands"));
        let mut changed = false;
        if r.visible(ui, &[t("Custom commands"), t(PLACEHOLDERS), t("Add command")]) {
            r.help(ui, t("Your own programs and scripts for the selected items or the current folder. They appear in Tools, in the context menu and in the command palette."));
            r.help(ui, t(PLACEHOLDERS));
            ui.add_space(6.0);
        }
        let run_as_admin = shared.platform.capabilities().run_as_admin;
        let commands = &mut shared.settings.custom_commands;
        let mut remove = None;
        let mut swap = None;
        let count = commands.len();
        for (i, command) in commands.iter_mut().enumerate() {
            if !r.visible(ui, &[&command.name, &command.program, t("Custom commands")]) {
                continue;
            }
            egui::Frame::group(ui.style()).inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let open = self.expanded == Some(i);
                    if ui.selectable_label(open, if open { "▾" } else { "▸" }).clicked() {
                        self.expanded = if open { None } else { Some(i) };
                    }
                    let name = egui::TextEdit::singleline(&mut command.name).hint_text(t("e.g. Open in VS Code"));
                    changed |= ui.add(name.desired_width(240.0)).changed();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(t("Delete")).clicked() {
                            remove = Some(i);
                        }
                        if ui.add_enabled(i + 1 < count, egui::Button::new("↓")).on_hover_text(t("Move down")).clicked()
                        {
                            swap = Some((i, i + 1));
                        }
                        if ui.add_enabled(i > 0, egui::Button::new("↑")).on_hover_text(t("Move up")).clicked() {
                            swap = Some((i - 1, i));
                        }
                    });
                });
                if self.expanded == Some(i) {
                    changed |= details(ui, command, run_as_admin);
                }
            });
            ui.add_space(4.0);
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
        if r.searching() {
            return changed;
        }
        ui.horizontal(|ui| {
            if ui.button(t("Add command")).clicked() {
                commands.push(CustomCommand { name: t("New command").to_owned(), ..Default::default() });
                self.expanded = Some(commands.len() - 1);
                changed = true;
            }
            if let Some((_, deleted)) = &self.deleted {
                ui.label(
                    RichText::new(filemar_core::tf!("“{}” deleted.", deleted.name)).color(r.palette.text_secondary),
                );
                if ui.link(t("Undo")).clicked()
                    && let Some((at, command)) = self.deleted.take()
                {
                    commands.insert(at.min(commands.len()), command);
                    changed = true;
                }
            }
        });
        changed
    }
}

/// The fields of one command; returns true when one changed.
fn details(ui: &mut Ui, c: &mut CustomCommand, run_as_admin: bool) -> bool {
    let mut changed = false;
    ui.add_space(4.0);
    let mut field = |ui: &mut Ui, label: &str, value: &mut String, hint: &str| {
        ui.horizontal(|ui| {
            label_column(ui, label, m::SETTINGS_LABEL_WIDTH, m::CONTROL_HEIGHT);
            let edit = egui::TextEdit::singleline(value).hint_text(hint).desired_width(f32::INFINITY);
            changed |= ui.add(edit).changed();
        });
    };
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

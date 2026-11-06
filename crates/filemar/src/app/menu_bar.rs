//! Menu bar built from the command registry: one menu per [`Menu`], separators between groups, submenus,
//! check marks for toggles and the shortcut on the right. Menus without a ready command are not shown.

use super::{App, Shared};
use crate::commands::{COMMANDS, Cmd, Command, Menu};
use crate::theme::metrics as m;
use egui::{AtomExt, Button, Ui, vec2};

impl App {
    pub(super) fn menu_bar(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let ctx = ui.ctx().clone();
        let mut clicked = None;
        let mut pick = None;
        let mut custom = None;
        egui::MenuBar::new().ui(ui, |ui| {
            for menu in Menu::ALL {
                if !COMMANDS.iter().any(|c| c.shown() && c.menu == menu) {
                    continue;
                }
                ui.menu_button(menu.label(), |ui| {
                    ui.set_min_width(m::MENU_MIN_WIDTH);
                    self.menu_items(ui, &ctx, shared, menu, &mut clicked);
                    if menu == Menu::Shell {
                        shell_menus(ui, shared, &mut pick);
                    }
                    if menu == Menu::Tools {
                        custom = self.custom_menu(ui, shared);
                    }
                });
            }
        });
        if let Some(cmd) = clicked {
            self.run_command(&ctx, cmd, shared);
        }
        if let Some(index) = custom {
            self.run_custom_command(index, shared);
            self.menu_bar_open = false;
        }
        if let Some(pick) = pick {
            self.apply_shell_pick(&ctx, pick, shared);
            self.menu_bar_open = false;
        }
    }

    pub(super) fn apply_shell_pick(&mut self, ctx: &egui::Context, pick: ShellPick, shared: &mut Shared) {
        match pick {
            ShellPick::Open(id) => self.open_shell(ctx, Some(&id), false, shared),
            ShellPick::OpenTab(id) => self.open_shell(ctx, Some(&id), true, shared),
            ShellPick::Default(id) => {
                shared.settings.default_shell = id;
                shared.save_settings();
            }
        }
    }

    pub(super) fn menu_items(
        &self,
        ui: &mut Ui,
        ctx: &egui::Context,
        shared: &Shared,
        menu: Menu,
        clicked: &mut Option<Cmd>,
    ) {
        let items: Vec<&Command> = COMMANDS.iter().filter(|c| c.shown() && c.menu == menu).collect();
        // Reserve the check mark column only in menus that have toggles, so labels line up.
        let check_column =
            items.iter().any(|c| c.submenu.is_none() && self.command_checked(ctx, c.id, shared).is_some());
        let mut last_group = None;
        let mut i = 0;
        while i < items.len() {
            let item = items[i];
            if last_group.is_some_and(|g| g != item.group) {
                ui.separator();
            }
            last_group = Some(item.group);
            if let Some(submenu) = item.submenu {
                let end = i + items[i..].iter().take_while(|c| c.submenu == Some(submenu)).count();
                let entries = &items[i..end];
                ui.menu_button(filemar_core::i18n::t(submenu), |ui| {
                    ui.set_min_width(m::MENU_MIN_WIDTH);
                    for entry in entries {
                        self.menu_item(ui, ctx, shared, entry, true, clicked);
                    }
                });
                i = end;
                continue;
            }
            self.menu_item(ui, ctx, shared, item, check_column, clicked);
            i += 1;
        }
    }

    pub(super) fn menu_item(
        &self,
        ui: &mut Ui,
        ctx: &egui::Context,
        shared: &Shared,
        item: &Command,
        check_column: bool,
        clicked: &mut Option<Cmd>,
    ) {
        let checked = self.command_checked(ctx, item.id, shared) == Some(true);
        let mut button = if check_column {
            let mark = if checked { "✓" } else { "" };
            Button::new((mark.atom_size(vec2(16.0, 16.0)), item.text()))
        } else {
            Button::new(item.text())
        };
        if let Some(text) = Self::shortcut_text(ctx, item.id) {
            button = button.shortcut_text(text);
        }
        if ui.add_enabled(self.command_enabled(item.id, shared), button).clicked() {
            *clicked = Some(item.id);
        }
    }
}

impl App {
    /// The custom commands at the end of the Tools menu (disabled where they do not apply to the selection).
    fn custom_menu(&self, ui: &mut Ui, shared: &Shared) -> Option<usize> {
        let commands = &shared.settings.custom_commands;
        let mut picked = None;
        if commands.iter().all(|c| c.program.trim().is_empty()) {
            return None;
        }
        ui.separator();
        for (i, command) in commands.iter().enumerate().filter(|(_, c)| !c.program.trim().is_empty()) {
            let enabled = self.list().is_some_and(|l| l.custom_applies(command));
            if ui.add_enabled(enabled, Button::new(&command.name)).clicked() {
                picked = Some(i);
            }
        }
        picked
    }
}

/// A shell chosen in the Shell menu's lists (detected at runtime, so not in the command table).
pub(super) enum ShellPick {
    Open(String),
    OpenTab(String),
    Default(String),
}

/// "Open shell", "Open shell as tab" and "Default shell" with one entry per detected shell.
pub(super) fn shell_menus(ui: &mut Ui, shared: &Shared, pick: &mut Option<ShellPick>) {
    let Some(shells) = shared.shells.get().filter(|s| !s.is_empty()) else { return };
    let default = filemar_core::terminal::shell::find(shells, &shared.settings.default_shell).map(|s| s.id.as_str());
    ui.separator();
    type Make = fn(String) -> ShellPick;
    let lists: [(&str, Make); 2] = [
        (filemar_core::i18n::t("Open shell"), ShellPick::Open),
        (filemar_core::i18n::t("Open shell as tab"), ShellPick::OpenTab),
    ];
    for (label, make) in lists {
        ui.menu_button(label, |ui| {
            ui.set_min_width(m::MENU_MIN_WIDTH);
            for shell in shells {
                if ui.button(&shell.name).clicked() {
                    *pick = Some(make(shell.id.clone()));
                }
            }
        });
    }
    ui.menu_button(filemar_core::i18n::t("Default shell"), |ui| {
        ui.set_min_width(m::MENU_MIN_WIDTH);
        for shell in shells {
            let mark = if default == Some(shell.id.as_str()) { "✓" } else { "" };
            if ui.button((mark.atom_size(vec2(16.0, 16.0)), shell.name.as_str())).clicked() {
                *pick = Some(ShellPick::Default(shell.id.clone()));
            }
        }
    });
}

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
        egui::MenuBar::new().ui(ui, |ui| {
            for menu in Menu::ALL {
                if !COMMANDS.iter().any(|c| c.ready && c.menu == menu) {
                    continue;
                }
                ui.menu_button(menu.label(), |ui| {
                    ui.set_min_width(m::MENU_MIN_WIDTH);
                    self.menu_items(ui, &ctx, shared, menu, &mut clicked);
                });
            }
        });
        if let Some(cmd) = clicked {
            self.run_command(&ctx, cmd, shared);
        }
    }

    fn menu_items(&self, ui: &mut Ui, ctx: &egui::Context, shared: &Shared, menu: Menu, clicked: &mut Option<Cmd>) {
        let items: Vec<&Command> = COMMANDS.iter().filter(|c| c.ready && c.menu == menu).collect();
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
                ui.menu_button(submenu, |ui| {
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

    fn menu_item(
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
            Button::new((mark.atom_size(vec2(16.0, 16.0)), item.label))
        } else {
            Button::new(item.label)
        };
        if let Some(text) = Self::shortcut_text(ctx, item.id) {
            button = button.shortcut_text(text);
        }
        if ui.add_enabled(self.command_enabled(item.id, shared), button).clicked() {
            *clicked = Some(item.id);
        }
    }
}

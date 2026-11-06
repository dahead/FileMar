//! Context menu of the file list, lean like FileMan's: Open – Clipboard – Edit – Organize – Details for items,
//! View – Clipboard/New – Organize for free space. Entries come from the command registry (label, shortcut,
//! enabled state); commands that are not ready yet are left out. On Windows "Show more options …" and
//! Shift+right-click open the system's full menu.

use super::{App, Shared};
use crate::commands::{COMMANDS, Cmd, Command};
use crate::theme::metrics as m;
use egui::{Context, Response, RichText, Ui};
use filemar_platform::ParentWindow;

impl App {
    /// Shows the context menu of the file list (`response` covers the list content).
    pub(super) fn list_context_menu(&mut self, ctx: &Context, response: &Response, shared: &mut Shared) {
        let has_selection = self.list().is_some_and(|l| l.has_selection());
        let shift = ctx.input(|i| i.modifiers.shift);
        if response.secondary_clicked() && shift && has_selection && shared.platform.capabilities().native_menu {
            self.native_menu(ctx, shared);
            return;
        }
        // Menu key or Shift+F10: the menu opens at the cursor item (Explorer).
        let by_key = !self.modal_open()
            && !ctx.text_edit_focused()
            && ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Menu)
                    || i.consume_key(egui::Modifiers::SHIFT, egui::Key::F10)
            });
        let mut open_by_key = None;
        if by_key {
            let anchor = self.list().and_then(|l| l.context_anchor()).filter(|p| response.rect.contains(*p));
            self.key_menu_at = Some(anchor.unwrap_or(response.rect.left_top() + egui::vec2(32.0, 32.0)));
            open_by_key = Some(egui::SetOpenCommand::Bool(true));
        }
        let mut clicked = None;
        let mut custom = None;
        let contents = |ui: &mut Ui, app: &App, clicked: &mut Option<Cmd>, custom: &mut Option<usize>| {
            ui.set_min_width(m::MENU_MIN_WIDTH);
            let mut menu = MenuBuilder { app, ctx, shared, clicked, custom, last_group: None };
            if has_selection {
                menu.item_menu(ui);
            } else {
                menu.background_menu(ui);
            }
        };
        response.context_menu(|ui| contents(ui, self, &mut clicked, &mut custom));
        if let Some(at) = self.key_menu_at {
            let shown = egui::Popup::menu(response)
                .id(egui::Id::unique("list_key_menu"))
                .at_position(at)
                .open_memory(open_by_key)
                .show(|ui| contents(ui, self, &mut clicked, &mut custom));
            if shown.is_none() {
                self.key_menu_at = None;
            }
        }
        if let Some(cmd) = clicked {
            self.run_command(ctx, cmd, shared);
        }
        if let Some(index) = custom {
            self.run_custom_command(index, shared);
        }
    }

    /// The system's context menu for the selection (or the shown folder) at the pointer.
    pub(super) fn native_menu(&mut self, ctx: &Context, shared: &Shared) {
        let Some(list) = self.list() else { return };
        let mut paths = list.selected_paths();
        if paths.is_empty() {
            paths.push(list.folder().to_path_buf());
        }
        let (inner, ppp) = ctx.input(|i| (i.viewport().inner_rect, i.viewport().native_pixels_per_point));
        let pointer = ctx.pointer_latest_pos().unwrap_or_else(|| ctx.content_rect().center());
        let at = inner.map_or(pointer, |r| r.min + pointer.to_vec2());
        let ppp = ppp.unwrap_or(1.0);
        let at = ((at.x * ppp).round() as i32, (at.y * ppp).round() as i32);
        if let Err(e) = shared.platform.show_native_menu(&paths, ParentWindow::default(), at)
            && let Some(list) = self.list_mut()
        {
            list.show_message(filemar_core::tf!("Cannot show the system menu: {}", e), true);
        }
    }
}

struct MenuBuilder<'a> {
    app: &'a App,
    ctx: &'a Context,
    shared: &'a Shared,
    clicked: &'a mut Option<Cmd>,
    /// A custom command was chosen (index).
    custom: &'a mut Option<usize>,
    /// Group of the last entry: a new group starts with a separator.
    last_group: Option<u8>,
}

impl MenuBuilder<'_> {
    fn item_menu(&mut self, ui: &mut Ui) {
        let list = self.app.list();
        let folders = list.map_or(0, |l| l.selected_folders());
        self.entry(ui, 0, Cmd::Open, true);
        if folders > 0 {
            self.entry(ui, 0, Cmd::OpenInNewTab, false);
            self.entry(ui, 0, Cmd::OpenInNewWindow, false);
        }
        if list.is_some_and(|l| l.can_open_location()) {
            self.entry(ui, 0, Cmd::OpenFileLocation, false);
        }
        self.entry(ui, 0, Cmd::OpenWith, false);
        self.entry(ui, 0, Cmd::QuickLook, false);
        self.entry(ui, 1, Cmd::Cut, false);
        self.entry(ui, 1, Cmd::Copy, false);
        if self.app.selected_single_folder().is_some() {
            self.entry(ui, 1, Cmd::PasteIntoFolder, false);
        }
        self.entry(ui, 1, Cmd::CopyPath, false);
        self.submenu(ui, 1, "Copy path as");
        if list.is_some_and(|l| l.selected_files() > 0) {
            self.entry(ui, 1, Cmd::CopyHash, false);
        }
        self.entry(ui, 2, Cmd::Rename, false);
        self.entry(ui, 2, Cmd::Delete, false);
        if list.is_some_and(|l| l.selected_zips() > 0) {
            self.entry(ui, 2, Cmd::ExtractHere, false);
            self.entry(ui, 2, Cmd::ExtractTo, false);
        }
        self.entry(ui, 2, Cmd::CompressToZip, false);
        self.entry(ui, 2, Cmd::CreateShortcut, false);
        if self.app.second_list_open() {
            self.entry(ui, 2, Cmd::CopyToSecondList, false);
            self.entry(ui, 2, Cmd::MoveToSecondList, false);
        }
        if folders > 0 && list.is_some_and(|l| l.selected_folders() == l.selected_paths().len()) {
            self.submenu(ui, 3, "Folder color");
        }
        self.custom_entries(ui, 4);
        if self.shared.platform.capabilities().native_menu {
            self.entry(ui, 5, Cmd::ShowMoreOptions, false);
        }
        self.entry(ui, 5, Cmd::Properties, false);
    }

    /// The custom commands meant for the context menu that apply to the selection (or the folder).
    fn custom_entries(&mut self, ui: &mut Ui, group: u8) {
        let Some(list) = self.app.list() else { return };
        for (i, command) in self.shared.settings.custom_commands.iter().enumerate() {
            if command.in_context_menu && list.custom_applies(command) {
                self.separator_for(ui, group);
                if ui.button(&command.name).clicked() {
                    *self.custom = Some(i);
                    ui.close();
                }
            }
        }
    }

    fn background_menu(&mut self, ui: &mut Ui) {
        self.submenu_of(ui, 0, "View", |c| matches!(c.id, Cmd::View(_)));
        self.submenu(ui, 0, "Sort by");
        self.entry(ui, 0, Cmd::Refresh, false);
        self.entry(ui, 1, Cmd::Paste, false);
        self.submenu_of(ui, 1, "New", |c| matches!(c.id, Cmd::NewFolder | Cmd::NewTextDocument));
        self.entry(ui, 1, Cmd::CopyPath, false);
        self.submenu(ui, 1, "Copy path as");
        self.entry(ui, 2, Cmd::ToggleFavorite, false);
        self.entry(ui, 2, Cmd::OpenInSystemFileManager, false);
        self.entry(ui, 2, Cmd::OpenInTerminal, false);
        self.custom_entries(ui, 3);
        self.entry(ui, 4, Cmd::Properties, false);
    }

    fn separator_for(&mut self, ui: &mut Ui, group: u8) {
        if self.last_group.is_some_and(|g| g != group) {
            ui.separator();
        }
        self.last_group = Some(group);
    }

    /// One command; `default`: the action of a double click, shown in bold (Explorer).
    fn entry(&mut self, ui: &mut Ui, group: u8, cmd: Cmd, default: bool) {
        let command = Command::get(cmd);
        if !command.shown() {
            return;
        }
        self.separator_for(ui, group);
        self.button(ui, command, default);
    }

    fn button(&mut self, ui: &mut Ui, command: &Command, default: bool) {
        let checked = self.app.command_checked(self.ctx, command.id, self.shared) == Some(true);
        let label = if checked { format!("✓  {}", command.text()) } else { command.text().to_owned() };
        let text = if default { RichText::new(label).strong() } else { RichText::new(label) };
        let mut button = egui::Button::new(text);
        if let Some(shortcut) = App::shortcut_text(self.ctx, command.id) {
            button = button.shortcut_text(shortcut);
        }
        if ui.add_enabled(self.app.command_enabled(command.id, self.shared), button).clicked() {
            *self.clicked = Some(command.id);
            ui.close();
        }
    }

    /// A registry submenu (all ready commands with `submenu == name`).
    fn submenu(&mut self, ui: &mut Ui, group: u8, name: &'static str) {
        self.submenu_of(ui, group, name, |c| c.submenu == Some(name));
    }

    fn submenu_of(&mut self, ui: &mut Ui, group: u8, label: &'static str, filter: impl Fn(&Command) -> bool) {
        self.separator_for(ui, group);
        ui.menu_button(filemar_core::i18n::t(label), |ui| {
            ui.set_min_width(m::MENU_MIN_WIDTH);
            for command in COMMANDS.iter().filter(|c| c.shown() && filter(c)) {
                self.button(ui, command, false);
            }
        });
    }
}

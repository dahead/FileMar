//! What the commands of the registry do, and their state (enabled, checked).

use super::App;
use crate::commands::{Cmd, Command, NO_FOLDER_COLOR};
use egui::ViewportCommand;
use filemar_core::folder_colors::PALETTE;

impl App {
    /// Runs `cmd` if it is ready and enabled.
    pub(super) fn run_command(&mut self, ctx: &egui::Context, cmd: Cmd) {
        if !Command::get(cmd).ready || !self.command_enabled(cmd) {
            return;
        }
        match cmd {
            Cmd::CloseWindow | Cmd::Exit => ctx.send_viewport_cmd(ViewportCommand::Close),
            Cmd::FullScreen => {
                let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!full));
            }
            Cmd::AlwaysShowMenuBar => {
                self.settings.always_show_menu = !self.settings.always_show_menu;
                self.menu_bar_open = false;
                self.saver.save(&self.settings);
            }
            Cmd::Theme(theme) => {
                self.settings.theme = theme;
                crate::theme::apply(ctx, theme);
                self.saver.save(&self.settings);
            }
            Cmd::CommandPalette => self.palette.toggle(),
            Cmd::HiddenItems => {
                self.settings.show_hidden = !self.settings.show_hidden;
                self.saver.save(&self.settings);
            }
            Cmd::ShowThumbnails => {
                self.settings.show_thumbnails = !self.settings.show_thumbnails;
                self.saver.save(&self.settings);
            }
            _ => self.run_list_command(ctx, cmd),
        }
        // A menu bar shown with Alt goes away again once it has done its job.
        if cmd != Cmd::AlwaysShowMenuBar {
            self.menu_bar_open = false;
        }
    }

    /// Commands acting on the file list.
    fn run_list_command(&mut self, ctx: &egui::Context, cmd: Cmd) {
        let Some(list) = self.list.as_mut() else { return };
        let settings = &mut self.settings;
        match cmd {
            Cmd::Open => list.open_selected(settings),
            Cmd::ParentFolder => list.go_up(settings),
            Cmd::Refresh => list.refresh(),
            Cmd::SelectAll => list.select_all(),
            Cmd::InvertSelection => list.invert_selection(),
            Cmd::Rename => list.begin_rename(),
            Cmd::CopyPath => ctx.copy_text(list.selected_paths_text()),
            Cmd::View(mode) => {
                list.set_mode(mode, settings);
                self.saver.save(settings);
            }
            Cmd::FolderColor(index) => {
                let color = (index != NO_FOLDER_COLOR).then(|| PALETTE[index as usize % PALETTE.len()].1);
                list.set_folder_color(color, settings);
                self.saver.save(settings);
            }
            _ => {}
        }
    }

    /// Whether `cmd` can run in the current state (context-dependent commands are disabled, not hidden).
    pub(super) fn command_enabled(&self, cmd: Cmd) -> bool {
        let Some(list) = &self.list else { return true };
        match cmd {
            Cmd::Open | Cmd::Rename => list.has_selection(),
            Cmd::ParentFolder => list.has_parent(),
            Cmd::FolderColor(_) => list.selected_folders() > 0,
            _ => true,
        }
    }

    /// `Some(state)` for toggles and choices, shown as a check mark.
    pub(super) fn command_checked(&self, ctx: &egui::Context, cmd: Cmd) -> Option<bool> {
        match cmd {
            Cmd::AlwaysShowMenuBar => Some(self.settings.always_show_menu),
            Cmd::FullScreen => Some(ctx.input(|i| i.viewport().fullscreen.unwrap_or(false))),
            Cmd::Theme(theme) => Some(self.settings.theme == theme),
            Cmd::HiddenItems => Some(self.settings.show_hidden),
            Cmd::ShowThumbnails => Some(self.settings.show_thumbnails),
            Cmd::View(mode) => self.list.as_ref().map(|l| l.mode() == mode),
            _ => None,
        }
    }

    /// "Ctrl+Shift+P" style text for the command's shortcut.
    pub(super) fn shortcut_text(ctx: &egui::Context, cmd: Cmd) -> Option<String> {
        Command::get(cmd).shortcut.map(|s| ctx.format_shortcut(&s))
    }
}

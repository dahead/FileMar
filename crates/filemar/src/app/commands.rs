//! What the commands of the registry do, and their state (enabled, checked).

use super::App;
use crate::commands::{Cmd, Command};
use egui::ViewportCommand;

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
            _ => {}
        }
        // A menu bar shown with Alt goes away again once it has done its job.
        if cmd != Cmd::AlwaysShowMenuBar {
            self.menu_bar_open = false;
        }
    }

    /// Whether `cmd` can run in the current state (context-dependent commands are disabled, not hidden).
    pub(super) fn command_enabled(&self, _cmd: Cmd) -> bool {
        true
    }

    /// `Some(state)` for toggles and choices, shown as a check mark.
    pub(super) fn command_checked(&self, ctx: &egui::Context, cmd: Cmd) -> Option<bool> {
        match cmd {
            Cmd::AlwaysShowMenuBar => Some(self.settings.always_show_menu),
            Cmd::FullScreen => Some(ctx.input(|i| i.viewport().fullscreen.unwrap_or(false))),
            Cmd::Theme(theme) => Some(self.settings.theme == theme),
            _ => None,
        }
    }

    /// "Ctrl+Shift+P" style text for the command's shortcut.
    pub(super) fn shortcut_text(ctx: &egui::Context, cmd: Cmd) -> Option<String> {
        Command::get(cmd).shortcut.map(|s| ctx.format_shortcut(&s))
    }
}

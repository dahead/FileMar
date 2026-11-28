//! Entries of the menus that are not in the command table because they are found at runtime: the detected shells
//! (Shell menu, command bar's shell drop-down: "New shell ▸", "New shell tab ▸", "Default shell ▸"), the saved
//! searches at the end of the Go menu and the custom commands at the end of the Tools menu (left out where they do
//! not apply to the selection).

use super::Root;
use crate::commands::{Cmd, Command, Menu};
use crate::shared::Shared;
use crate::widgets::menu::MenuEntry;
use filemar_core::i18n::t;
use gpui::{BorrowAppContext as _, Context};

impl Root {
    /// What follows the table's commands in `menu`.
    pub(super) fn menu_extras(&self, menu: Menu, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        match menu {
            Menu::Shell => self.default_shell_menu(cx),
            Menu::Tools => self.custom_entries(cx),
            Menu::Go => self.saved_search_menu(cx),
            _ => Vec::new(),
        }
    }

    /// "New shell ▸" (`as_tab`: "New shell tab ▸"): the default shell first, with the command's shortcut, then the
    /// other detected shells. `None` while the shells are not known yet.
    pub(super) fn new_shell_submenu(&self, as_tab: bool, cx: &mut Context<Self>) -> Option<MenuEntry> {
        let shared = Shared::get(cx);
        let shells = shared.shell_list().filter(|s| !s.is_empty())?;
        let default =
            filemar_core::terminal::shell::find(&shells, &shared.settings.default_shell).map(|s| s.id.clone());
        let command = Command::get(if as_tab { Cmd::NewShellTab } else { Cmd::NewShell });
        let entity = cx.entity();
        let entry = |shell: &filemar_core::terminal::shell::ShellInfo| {
            let (entity, id) = (entity.clone(), shell.id.clone());
            MenuEntry::item(shell.name.clone(), move |window, cx| {
                entity.update(cx, |root, cx| root.open_shell(Some(&id), as_tab, window, cx));
            })
        };
        let mut entries = Vec::with_capacity(shells.len() + 1);
        let first = default.as_deref().and_then(|d| shells.iter().find(|s| s.id == d)).unwrap_or(&shells[0]);
        entries.push(entry(first).shortcut(command.shortcut_label(cx)));
        let others: Vec<MenuEntry> = shells.iter().filter(|s| s.id != first.id).map(entry).collect();
        if !others.is_empty() {
            entries.push(MenuEntry::Separator);
            entries.extend(others);
        }
        Some(MenuEntry::submenu(command.text(), entries))
    }

    /// "Default shell ▸": the shell "New shell" starts.
    fn default_shell_menu(&self, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let shared = Shared::get(cx);
        let Some(shells) = shared.shell_list().filter(|s| !s.is_empty()) else { return Vec::new() };
        let default =
            filemar_core::terminal::shell::find(&shells, &shared.settings.default_shell).map(|s| s.id.clone());
        let entries = shells
            .iter()
            .map(|shell| {
                let id = shell.id.clone();
                MenuEntry::item(shell.name.clone(), move |_, cx| {
                    cx.update_global::<Shared, _>(|s, cx| {
                        s.settings.default_shell = id.clone();
                        s.save_settings(cx);
                    });
                })
                .checked(default.as_deref() == Some(shell.id.as_str()))
            })
            .collect();
        vec![MenuEntry::Separator, MenuEntry::submenu(t("common.default_shell"), entries)]
    }

    fn custom_entries(&self, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let commands = Shared::get(cx).settings.custom_commands.clone();
        if commands.iter().all(|c| c.program.trim().is_empty()) {
            return Vec::new();
        }
        let entity = cx.entity();
        let mut out = vec![MenuEntry::Separator];
        for (i, command) in commands.iter().enumerate().filter(|(_, c)| !c.program.trim().is_empty()) {
            let enabled = self.custom_applies(command, cx);
            let entity = entity.clone();
            out.push(
                MenuEntry::item(command.name.clone(), move |_, cx| {
                    entity.update(cx, |root, cx| root.run_custom_command(i, cx));
                })
                .enabled(enabled),
            );
        }
        out
    }
}

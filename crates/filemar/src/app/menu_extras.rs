//! Entries of the menus that are not in the command table because they are found at runtime: the detected shells
//! (Shell menu, command bar's shell drop-down: "New shell ▸", "New shell tab ▸", "Default shell ▸"), the saved
//! searches at the end of the Go menu and the custom commands at the end of the Tools menu (left out where they do
//! not apply to the selection).

use super::Root;
use super::command_state::CommandStates;
use super::item_actions;
use super::terminal_actions::ShellTarget;
use super::workspace;
use crate::app_state::discovery::Discovery;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{Cmd, Command, Menu};
use crate::widgets::menu::MenuEntry;
use filemar_i18n::t;
use gpui::{App, Context, Entity};

/// What follows the table's commands in `menu`.
pub(super) fn extras(menu: Menu, states: &CommandStates<'_>, cx: &mut Context<Root>) -> Vec<MenuEntry> {
    match menu {
        Menu::Shell => default_shell_menu(cx),
        Menu::Tools => custom_entries(states, cx),
        Menu::Go => super::saved_searches::go_menu(states.read(), cx),
        _ => Vec::new(),
    }
}

/// "New shell ▸" (for a shell tab: "New shell tab ▸"): the default shell first, with the command's shortcut, then
/// the other detected shells. `None` while the shells are not known yet.
pub(super) fn new_shell_submenu(target: ShellTarget, entity: &Entity<Root>, cx: &App) -> Option<MenuEntry> {
    let settings = SettingsStore::read(cx);
    let shells = Discovery::get(cx).shell_list(&settings.terminal.custom_shells).filter(|s| !s.is_empty())?;
    let default = filemar_core::launch::find_shell(&shells, &settings.terminal.default_shell).map(|s| s.id.clone());
    let command = Command::get(match target {
        ShellTarget::Pane => Cmd::NewShell,
        ShellTarget::Tab => Cmd::NewShellTab,
    });
    let entry = |shell: &filemar_core::launch::ShellInfo| {
        let (entity, id) = (entity.clone(), shell.id.clone());
        MenuEntry::item(shell.name.clone(), move |window, cx| {
            entity.update(cx, |root, cx| {
                root.with_part(workspace::at, window, cx, |w, wcx| w.shells().open_shell(Some(&id), target, wcx))
            });
        })
    };
    let mut entries = Vec::with_capacity(shells.len() + 1);
    let first = default.as_deref().and_then(|d| shells.iter().find(|s| s.id == d)).unwrap_or(&shells[0]);
    entries.push(entry(first).shortcut(crate::commands::keymap::shortcut_label(command.id, cx)));
    let others: Vec<MenuEntry> = shells.iter().filter(|s| s.id != first.id).map(entry).collect();
    if !others.is_empty() {
        entries.push(MenuEntry::Separator);
        entries.extend(others);
    }
    Some(MenuEntry::submenu(command.text(), entries))
}

/// "Default shell ▸": the shell "New shell" starts.
fn default_shell_menu(cx: &App) -> Vec<MenuEntry> {
    let settings = SettingsStore::read(cx);
    let Some(shells) = Discovery::get(cx).shell_list(&settings.terminal.custom_shells).filter(|s| !s.is_empty()) else {
        return Vec::new();
    };
    let default = filemar_core::launch::find_shell(&shells, &settings.terminal.default_shell).map(|s| s.id.clone());
    let entries = shells
        .iter()
        .map(|shell| {
            let id = shell.id.clone();
            MenuEntry::item(shell.name.clone(), move |_, cx| {
                SettingsStore::change(cx, |s| {
                    s.terminal.default_shell = id.clone();
                });
            })
            .checked(default.as_deref() == Some(shell.id.as_str()))
        })
        .collect();
    vec![MenuEntry::Separator, MenuEntry::submenu(t("common.default_shell"), entries)]
}

/// The custom commands at the end of the Tools menu (disabled where they do not apply to the selection).
fn custom_entries(states: &CommandStates<'_>, cx: &App) -> Vec<MenuEntry> {
    let commands = SettingsStore::read(cx).tools.custom_commands.clone();
    if commands.iter().all(|c| c.program.trim().is_empty()) {
        return Vec::new();
    }
    let entity = states.entity();
    let mut out = vec![MenuEntry::Separator];
    for (i, command) in commands.iter().enumerate().filter(|(_, c)| !c.program.trim().is_empty()) {
        let enabled = super::item_actions::custom_applies(states.read(), command, cx);
        let entity = entity.clone();
        out.push(
            MenuEntry::item(command.name.clone(), move |window, cx| {
                entity.update(cx, |root, cx| {
                    root.with_part(item_actions::at, window, cx, |_, wcx| item_actions::run_custom_command(i, wcx))
                });
            })
            .enabled(enabled),
        );
    }
    out
}

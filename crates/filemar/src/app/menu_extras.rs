//! Entries of the menus that are not in the command table because they are found at runtime: the detected shells
//! (Shell menu, command bar's shell drop-down, tab bar's "+" and tab menus: "New shell ▸", "New shell tab ▸",
//! "Default shell ▸"), the saved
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
use filemar_core::custom_commands::CustomCommand;
use filemar_i18n::t;
use filemar_ui_base::keys::AsKeystroke;
use gpui::{App, Context, Entity};
use gpui_popup_menu::{MenuEntry, MenuItem, Submenu};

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
    let default = filemar_core::launch::find_shell(&shells, settings.terminal.default_shell.as_ref());
    let command = Command::get(match target {
        ShellTarget::Pane => Cmd::NewShell,
        ShellTarget::Tab => Cmd::NewShellTab,
    });
    let entry = |shell: &filemar_core::launch::ShellInfo| {
        let (entity, id) = (entity.clone(), shell.id.clone());
        MenuItem::new(shell.name.to_string(), move |window, cx| {
            entity.update(cx, |root, cx| {
                root.with_part(workspace::at, window, cx, |w, wcx| w.shells().open_shell(Some(&id), target, wcx))
            });
        })
    };
    let mut entries = Vec::with_capacity(shells.len() + 1);
    let first = default.unwrap_or(&shells[0]);
    entries.push(
        entry(first).shortcut(crate::commands::keymap::applying(command.id, cx).map(AsKeystroke::keystroke)).into(),
    );
    let others: Vec<MenuEntry> = shells.iter().filter(|s| s.id != first.id).map(|s| entry(s).into()).collect();
    if !others.is_empty() {
        entries.push(MenuEntry::Separator);
        entries.extend(others);
    }
    Some(Submenu::new(command.text(), entries).into())
}

/// "New shell tab ▸" where the menu bar may be hidden (right click on the tab bar's "+", a tab's context menu): the
/// detected shells; until they are known, the plain command, which starts the default shell.
pub(super) fn new_shell_tab_entry(entity: &Entity<Root>, cx: &App) -> MenuEntry {
    new_shell_submenu(ShellTarget::Tab, entity, cx).unwrap_or_else(|| {
        let (entity, command) = (entity.clone(), Command::get(Cmd::NewShellTab));
        MenuItem::new(command.text(), move |window, cx| {
            entity.update(cx, |root, cx| {
                root.with_part(workspace::at, window, cx, |w, wcx| w.shells().open_shell(None, ShellTarget::Tab, wcx))
            });
        })
        .shortcut(crate::commands::keymap::applying(command.id, cx).map(AsKeystroke::keystroke))
        .into()
    })
}

/// "Default shell ▸": the shell "New shell" starts.
fn default_shell_menu(cx: &App) -> Vec<MenuEntry> {
    let settings = SettingsStore::read(cx);
    let Some(shells) = Discovery::get(cx).shell_list(&settings.terminal.custom_shells).filter(|s| !s.is_empty()) else {
        return Vec::new();
    };
    let default = filemar_core::launch::find_shell(&shells, settings.terminal.default_shell.as_ref()).map(|s| &s.id);
    let entries = shells
        .iter()
        .map(|shell| {
            let id = shell.id.clone();
            MenuItem::new(shell.name.to_string(), move |_, cx| {
                SettingsStore::change(cx, |s| {
                    s.terminal.default_shell = Some(id.clone());
                });
            })
            .checked(default == Some(&shell.id))
            .into()
        })
        .collect();
    vec![MenuEntry::Separator, Submenu::new(t("common.default_shell"), entries).into()]
}

/// The custom commands at the end of the Tools menu (disabled where they do not apply to the selection).
fn custom_entries(states: &CommandStates<'_>, cx: &App) -> Vec<MenuEntry> {
    let commands = SettingsStore::read(cx).tools.custom_commands.clone();
    let mut ready = filemar_core::custom_commands::ready(&commands).peekable();
    if ready.peek().is_none() {
        return Vec::new();
    }
    let mut out = vec![MenuEntry::Separator];
    out.extend(ready.map(|command| custom_entry(command, states, cx)));
    out
}

/// The entry that runs custom `command` (disabled where it does not apply to the selection).
pub(super) fn custom_entry(command: &CustomCommand, states: &CommandStates<'_>, cx: &App) -> MenuEntry {
    let enabled = super::item_actions::custom_applies(states.read(), command, cx);
    let (entity, id) = (states.entity().clone(), command.id);
    MenuItem::new(command.name.clone(), move |window, cx| {
        entity.update(cx, |root, cx| {
            root.with_part(item_actions::at, window, cx, |_, wcx| item_actions::run_custom_command(id, wcx))
        });
    })
    .enabled(enabled)
    .into()
}

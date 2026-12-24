//! Rows of the menus that are not in the command table because they are found at runtime: the detected shells
//! (Shell menu, command bar's shell drop-down, tab bar's "+" and tab menus: "New shell ▸", "New shell tab ▸",
//! "Default shell ▸"), the saved
//! searches at the end of the Go menu and the custom commands at the end of the Tools menu (left out where they do
//! not apply to the selection).

use super::Root;
use super::command_state::CommandStates;
use super::found::Found;
use super::menu_row::MenuRow;
use super::part::WinRead;
use super::terminal_actions::ShellTarget;
use super::workspace;
use crate::app_state::discovery::Discovery;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{Cmd, Command, Menu, keymap};
use filemar_core::custom_commands::CustomCommand;
use filemar_core::launch::ShellInfo;
use filemar_i18n::t;
use filemar_ui_base::keys::AsKeystroke;
use gpui::{App, Entity};
use gpui_popup_menu::{MenuEntry, MenuItem};

/// What follows the table's commands in `menu`.
pub(super) fn extras(menu: Menu, cx: &App) -> Vec<MenuRow<Found>> {
    match menu {
        Menu::Shell => default_shell_rows(cx),
        Menu::Tools => custom_rows(cx),
        Menu::Go => super::saved_searches::go_rows(cx),
        _ => Vec::new(),
    }
}

/// "New shell ▸" (for a shell tab: "New shell tab ▸"): the default shell first, with the command's shortcut, then
/// the other detected shells. `None` while the shells are not known yet.
pub(super) fn new_shell_row(target: ShellTarget, cx: &App) -> Option<MenuRow<Found>> {
    let settings = SettingsStore::read(cx);
    let shells = Discovery::get(cx).shell_list(&settings.terminal.custom_shells).filter(|s| !s.is_empty())?;
    let default = filemar_core::launch::find_shell(&shells, settings.terminal.default_shell.as_ref());
    let command = Command::get(match target {
        ShellTarget::Pane => Cmd::NewShell,
        ShellTarget::Tab => Cmd::NewShellTab,
    });
    let row = |shell: &ShellInfo, shortcut| {
        MenuRow::choice(Found::NewShell { shell: shell.id.clone(), target }, shell.name.to_string(), shortcut)
    };
    let first = default.unwrap_or(&shells[0]);
    let mut rows = vec![row(first, keymap::applying(command.id, cx))];
    let mut others = shells.iter().filter(|s| s.id != first.id).peekable();
    if others.peek().is_some() {
        rows.push(MenuRow::Separator);
        rows.extend(others.map(|shell| row(shell, None)));
    }
    Some(MenuRow::submenu(command.text(), rows))
}

/// "New shell tab ▸" where the menu bar may be hidden (right click on the tab bar's "+", a tab's context menu): the
/// detected shells; until they are known, the plain command, which starts the default shell.
pub(super) fn new_shell_tab_entry(read: WinRead<'_>, entity: &Entity<Root>, cx: &App) -> MenuEntry {
    if let Some(row) = new_shell_row(ShellTarget::Tab, cx) {
        return row.entry(&|row| row.found_entry(read, entity, cx));
    }
    let (entity, command) = (entity.clone(), Command::get(Cmd::NewShellTab));
    MenuItem::new(command.text(), move |window, cx| {
        entity.update(cx, |root, cx| {
            root.with_part(workspace::at, window, cx, |w, wcx| w.shells().open_shell(None, ShellTarget::Tab, wcx))
        });
    })
    .shortcut(keymap::applying(command.id, cx).map(AsKeystroke::keystroke))
    .into()
}

/// "Default shell ▸": the shell "New shell" starts.
fn default_shell_rows(cx: &App) -> Vec<MenuRow<Found>> {
    let settings = SettingsStore::read(cx);
    let Some(shells) = Discovery::get(cx).shell_list(&settings.terminal.custom_shells).filter(|s| !s.is_empty()) else {
        return Vec::new();
    };
    let row = |shell: &ShellInfo| MenuRow::choice(Found::DefaultShell(shell.id.clone()), shell.name.to_string(), None);
    vec![MenuRow::Separator, MenuRow::submenu(t("common.default_shell"), shells.iter().map(row).collect())]
}

/// The custom commands at the end of the Tools menu (disabled where they do not apply to the selection).
fn custom_rows(cx: &App) -> Vec<MenuRow<Found>> {
    let mut ready = filemar_core::custom_commands::ready(&SettingsStore::read(cx).tools.custom_commands).peekable();
    if ready.peek().is_none() {
        return Vec::new();
    }
    let mut out = vec![MenuRow::Separator];
    out.extend(ready.map(custom_row));
    out
}

/// The row that runs custom `command`.
fn custom_row(command: &CustomCommand) -> MenuRow<Found> {
    MenuRow::choice(Found::CustomCommand(command.id), command.name.clone(), None)
}

/// The entry that runs custom `command` (disabled where it does not apply to the selection).
pub(super) fn custom_entry(command: &CustomCommand, states: &CommandStates<'_>, cx: &App) -> MenuEntry {
    custom_row(command).entry(&|row| row.found_entry(states.read(), states.entity(), cx))
}

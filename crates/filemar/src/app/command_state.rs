//! State of commands for menus, the command bar and the palette: whether a command can run now
//! ([`Root::command_enabled`]) and whether a toggle or choice is on ([`Root::command_checked`], a check mark).
//! The menus' and the command bar's builders read them through [`CommandStates`].

use super::Root;
use super::menu_row::{ChoiceRow, MenuChoice, MenuRow};
use super::part::WinRead;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{Cmd, Command, TabSlot};
use crate::tabs::Tabs;
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::place_label::PlaceLabel as _;
use gpui::{App, Context, Entity, Window};
use gpui_popup_menu::{MenuEntry, MenuItem};

/// The window's command states for a builder of menu entries or buttons: whether a command can run now and its check
/// mark, as the window's parts answer them, what the builder reads of the window, and the window's entity its
/// entries call back.
pub(super) struct CommandStates<'a> {
    root: &'a Root,
    window: &'a Window,
    entity: Entity<Root>,
}

impl<'a> CommandStates<'a> {
    pub(super) fn of(root: &'a Root, window: &'a Window, cx: &Context<Root>) -> Self {
        Self { root, window, entity: cx.entity() }
    }

    /// Whether `cmd` can run now.
    pub(super) fn enabled(&self, cmd: Cmd, cx: &App) -> bool {
        self.root.command_enabled(cmd, cx)
    }

    /// `Some(state)` for toggles and choices, shown as a check mark.
    pub(super) fn checked(&self, cmd: Cmd, cx: &App) -> Option<bool> {
        self.root.command_checked(cmd, self.window, cx)
    }

    /// What the builder reads of the window.
    pub(super) fn read(&self) -> WinRead<'a> {
        self.root.win_read()
    }

    /// The window's entity, for the entries' actions.
    pub(super) fn entity(&self) -> &Entity<Root> {
        &self.entity
    }

    /// A menu entry that runs `cmd`, with its shortcut, check mark and enabled state.
    pub(super) fn entry(&self, cmd: Cmd, cx: &App) -> MenuEntry {
        let entity = self.entity.clone();
        let run = move |window: &mut Window, cx: &mut App| {
            entity.update(cx, |root, cx| root.run_command(cmd, window, cx));
        };
        let mut entry = crate::command_menu::item(Command::get(cmd), run, cx).enabled(self.enabled(cmd, cx));
        if let Some(on) = self.checked(cmd, cx) {
            entry = entry.checked(on);
        }
        if let Some(color) = cmd.folder_color() {
            entry = entry.dot(color.to_rgba());
        }
        if let Cmd::SwitchTab(slot) = cmd {
            entry = self.tab_slot_entry(entry, slot, cx);
        }
        entry.into()
    }

    /// A row of the menu bar as an entry: its commands run in the window.
    pub(super) fn row_entry(&self, row: MenuRow<MenuChoice>, cx: &App) -> MenuEntry {
        row.entry(&|row: ChoiceRow<MenuChoice>| match row.choice {
            MenuChoice::Command(cmd) => self.entry(cmd, cx),
            MenuChoice::Found(ref found) => {
                let found = found.clone();
                row.with(found).found_entry(self.read(), &self.entity, cx)
            }
        })
    }

    /// The entry of a number key's tab: a numbered slot is named as its tab is titled in the tab bar, the last tab
    /// keeps its name; both show the tab's address on hover.
    fn tab_slot_entry(&self, entry: MenuItem, slot: TabSlot, cx: &App) -> MenuItem {
        let tabs = self.read().tabs().strip().tabs();
        let Some(tab) = slot.tab(tabs.len()).map(|i| &tabs[i]) else { return entry };
        let entry = match slot {
            TabSlot::Nth(_) => entry.labeled(tab.title(cx).into_owned()),
            TabSlot::Last => entry,
        };
        entry.tooltip(tab.place().address(&[]).into_owned())
    }
}

impl Root {
    /// Whether `cmd` can run now: the window's rules first (the navigation pane's row, a command needing a list while
    /// the tab shows none), then the part that owns it, then the item rules over the active list's selection.
    pub(crate) fn command_enabled(&self, cmd: Cmd, cx: &App) -> bool {
        // An item command started from the navigation pane acts on its row, whatever the tab shows.
        let row_rule = |row| super::items::row_rule(cmd, row, self.win_read(), cx);
        if let Some(on) = self.panes.pane().pane_target().and_then(row_rule) {
            return on;
        }
        if Command::get(cmd).scope.needs_list() && !shows_list(&self.workspace.tabs) {
            return false;
        }
        let (part, read) = super::commands::target(self, crate::commands::owner(cmd));
        part.enabled(cmd, read, cx)
            .or_else(|| {
                read.active_pane().and_then(|p| super::items::list_item_rule(cmd, p.read(cx).shown(cx), read, cx))
            })
            .unwrap_or(true)
    }

    /// `Some(state)` for toggles and choices, shown as a check mark: a setting's toggle shows the setting, else
    /// the part that owns `cmd` answers.
    pub(crate) fn command_checked(&self, cmd: Cmd, window: &Window, cx: &App) -> Option<bool> {
        if let crate::commands::Kind::Toggle(toggle) = Command::get(cmd).kind {
            return Some((toggle.get)(SettingsStore::read(cx)));
        }
        let (part, read) = super::commands::target(self, crate::commands::owner(cmd));
        part.checked(cmd, read, cx).or_else(|| match cmd {
            Cmd::FullScreen => Some(window.is_fullscreen()),
            _ => None,
        })
    }
}

/// The active tab shows a file list (not the jobs view or a shell tab).
fn shows_list(tabs: &Tabs) -> bool {
    let tab = tabs.strip().active_tab();
    tab.kind().shows_list() && tab.content().list().is_some()
}

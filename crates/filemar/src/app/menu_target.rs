//! What the item menu's commands act on ([`MenuTarget`]): the active list's selection, or a row of the navigation
//! pane. The one item menu (module `context_menu`) asks its target whether a command can run there and runs it
//! there, and takes from it what only one of them has: the selection's custom commands, tags and This PC's drive
//! entries, a row's own entries (expand, move, connection, drive, sync pair, emptying the trash).

use super::Root;
use super::command_state::CommandStates;
use super::item_actions;
use super::part::{WinRead, WindowRequest};
use crate::app_state::settings_store::SettingsStore;
use crate::commands::Cmd;
use crate::network::NetworkMonitor;
use crate::sidebar::Row;
use filemar_fs::path::Place;
use filemar_i18n::t;
use gpui::{App, Entity, Window};
use gpui_popup_menu::{MenuEntry, MenuItem, Submenu};

/// A row's own entries in the item menu, by where they stand.
#[derive(Default)]
pub(super) struct RowEntries {
    /// After the open commands: expand or collapse the folder, show a favorite file in its folder.
    pub(super) open: Vec<MenuEntry>,
    /// Among the marks: move the favorite up or down.
    pub(super) marks: Vec<MenuEntry>,
    /// Before "More": the system's file manager, connection, drive, cloud and sync entries, emptying the trash.
    pub(super) place: Vec<MenuEntry>,
}

/// Where in the item menu a target's own entries stand.
#[derive(Clone, Copy)]
pub(super) enum OwnSlot {
    Open,
    Marks,
    Place,
}

/// What the item menu's commands act on.
pub(super) enum MenuTarget<'a> {
    /// The active list's selection (or what its view picked), with the window's command states.
    Selection(&'a CommandStates<'a>),
    /// A row of the navigation pane, what the window holds besides, the window, and the row's own entries.
    Row { row: &'a Row, read: WinRead<'a>, entity: Entity<Root>, own: RowEntries },
}

impl<'a> MenuTarget<'a> {
    /// What the menu reads of the window.
    pub(super) fn read(&self) -> WinRead<'a> {
        match self {
            MenuTarget::Selection(states) => states.read(),
            MenuTarget::Row { read, .. } => *read,
        }
    }

    /// The window's entity, for the entries' actions.
    pub(super) fn entity(&self) -> &Entity<Root> {
        match self {
            MenuTarget::Selection(states) => states.entity(),
            MenuTarget::Row { entity, .. } => entity,
        }
    }

    /// Whether `cmd` can run on the target now.
    pub(super) fn enabled(&self, cmd: Cmd, cx: &App) -> bool {
        match self {
            MenuTarget::Selection(states) => states.enabled(cmd, cx),
            // Every command a row offers has a rule for rows: what has none does not act on it.
            MenuTarget::Row { row, read, .. } => super::items::row_rule(cmd, row, *read, cx).unwrap_or(false),
        }
    }

    /// `Some(state)` for toggles and choices, shown as a check mark (a row's commands have none).
    pub(super) fn checked(&self, cmd: Cmd, cx: &App) -> Option<bool> {
        match self {
            MenuTarget::Selection(states) => states.checked(cmd, cx),
            MenuTarget::Row { .. } => None,
        }
    }

    /// The action of an entry that runs `cmd` on the target: on the selection, or on the row (its command goes to
    /// its owner like from anywhere else, with the row as what it acts on).
    pub(super) fn run(&self, cmd: Cmd) -> impl Fn(&mut Window, &mut App) + 'static {
        let entity = self.entity().clone();
        let row = match self {
            MenuTarget::Selection(_) => None,
            MenuTarget::Row { row, .. } => Some((*row).clone()),
        };
        move |window: &mut Window, cx: &mut App| {
            entity.update(cx, |root, cx| match &row {
                None => root.run_command(cmd, window, cx),
                Some(row) => root.ask(WindowRequest::RunOnRow(cmd, row.clone()), window, cx),
            })
        }
    }

    /// The selection is in the trash (a row never is: the trash's row is a place).
    pub(super) fn in_trash(&self, cx: &App) -> bool {
        match self {
            MenuTarget::Selection(states) => states.read().active_list().is_some_and(|l| l.read(cx).in_trash()),
            MenuTarget::Row { .. } => false,
        }
    }

    /// The items are folders only.
    pub(super) fn folders_only(&self, cx: &App) -> bool {
        match self {
            MenuTarget::Selection(states) => {
                let read = states.read();
                let Some(pane) = read.active_pane() else { return false };
                let list = pane.read(cx).shown(cx);
                let folders = list.selected_folder_paths().len();
                let items = if list.has_view_targets() { list.targets().len() } else { list.selected_count() };
                folders > 0 && folders == items
            }
            MenuTarget::Row { row, .. } => !row.is_file(),
        }
    }

    /// The items are what a compare view shows (its duplicates).
    pub(super) fn in_compare_view(&self, cx: &App) -> bool {
        match self {
            MenuTarget::Selection(states) => states.read().active_list().is_some_and(|l| l.read(cx).in_compare_view()),
            MenuTarget::Row { .. } => false,
        }
    }

    /// The target is one folder on this computer (an rsync pair's local folder, a folder to read ahead).
    pub(super) fn single_local_folder(&self, cx: &App) -> bool {
        match self {
            MenuTarget::Selection(states) => {
                super::clipboard::selected_single_folder(states.read().active_pane(), cx).is_some()
            }
            MenuTarget::Row { row, .. } => row.local_folder().is_some(),
        }
    }

    /// How many items there are and how many of them are favorites.
    pub(super) fn favorites(&self, cx: &App) -> (usize, usize) {
        match self {
            MenuTarget::Selection(states) => super::items::item_favorites(None, states.read().active_pane(), cx),
            MenuTarget::Row { row, .. } => super::items::item_favorites(Some(row), None, cx),
        }
    }

    /// The folders that open in new tabs or windows.
    pub(super) fn open_folders(&self, cx: &App) -> Vec<Place> {
        match self {
            MenuTarget::Selection(states) => super::items::target_folders(None, states.read().active_pane(), cx),
            MenuTarget::Row { row, .. } => super::items::target_folders(Some(row), None, cx),
        }
    }

    /// "Tags ▸" when the items can carry tags.
    pub(super) fn tags_menu(&self, cx: &App) -> Option<MenuEntry> {
        match self {
            MenuTarget::Selection(states) => {
                let read = states.read();
                // One item the view picked, whose tags the list has not read: as for a row of the pane.
                if let Some(pane) = read.active_pane()
                    && let list = pane.read(cx).shown(cx)
                    && list.has_view_targets()
                {
                    let targets = list.targets();
                    let [one] = &targets.items[..] else { return None };
                    let local = targets.folder.as_ref().is_some_and(Place::tags_writable);
                    return local.then(|| super::tagging::item_tags_menu(one.path.clone(), states.entity(), cx));
                }
                read.active_list()
                    .is_some_and(|l| l.read(cx).tags_writable())
                    .then(|| states.row_entry(super::tagging::tags_row(cx), cx))
            }
            // Tags are stored only on this computer.
            MenuTarget::Row { row, entity, .. } => {
                let path = row.command_path().filter(|_| !row.state.dim && !row.is_virtual() && row.items_local())?;
                Some(super::tagging::item_tags_menu(path, entity, cx))
            }
        }
    }

    /// "Custom commands ▸": the custom commands meant for the context menu that apply to the selection; left out
    /// while there is none (a row has none).
    pub(super) fn custom_commands(&self, cx: &App) -> Option<MenuEntry> {
        let MenuTarget::Selection(states) = self else { return None };
        let commands = &SettingsStore::read(cx).tools.custom_commands;
        let entries: Vec<MenuEntry> = filemar_core::custom_commands::ready(commands)
            .filter(|c| c.in_context_menu)
            .map(|command| {
                let (entity, id) = (states.entity().clone(), command.id);
                MenuItem::new(command.name.clone(), move |window, cx| {
                    entity.update(cx, |root, cx| {
                        root.with_part(item_actions::at, window, cx, |_, wcx| item_actions::run_custom_command(id, wcx))
                    });
                })
                .enabled(item_actions::custom_applies(states.read(), command, cx))
                .into()
            })
            .collect();
        (!entries.is_empty()).then(|| Submenu::new(t("common.custom_commands"), entries).into())
    }

    /// The target's own entries at `slot`: a row's (taken, they are pushed once), and for the selection a network
    /// drive's or mount's entries in This PC at the place slot.
    pub(super) fn own_entries(&mut self, slot: OwnSlot, cx: &App) -> Vec<MenuEntry> {
        match (self, slot) {
            (MenuTarget::Selection(states), OwnSlot::Place) => this_pc_entries(states, cx),
            (MenuTarget::Selection(_), OwnSlot::Open | OwnSlot::Marks) => Vec::new(),
            (MenuTarget::Row { own, .. }, OwnSlot::Open) => std::mem::take(&mut own.open),
            (MenuTarget::Row { own, .. }, OwnSlot::Marks) => std::mem::take(&mut own.marks),
            (MenuTarget::Row { own, .. }, OwnSlot::Place) => std::mem::take(&mut own.place),
        }
    }
}

/// A network drive or mount selected in This PC: Disconnect, or Reconnect for a remembered drive (like the
/// navigation pane's menu), and its volume's entries.
fn this_pc_entries(states: &CommandStates<'_>, cx: &App) -> Vec<MenuEntry> {
    let Some(pane) = states.read().active_pane() else { return Vec::new() };
    let list = pane.read(cx).shown(cx);
    if !matches!(list.place(), Some(Place::ThisPc)) {
        return Vec::new();
    }
    let [one] = &list.targets().items[..] else { return Vec::new() };
    let path = one.path.clone();
    let mut entries = super::volumes::volume_entries(&path, &states.entity().downgrade(), cx);
    let Some(location) = crate::archive::local_path(&path) else { return entries };
    let Some(action) = NetworkMonitor::get(cx).action_at(&location) else { return entries };
    entries.push(
        MenuItem::new(action.label(), move |_, cx| {
            NetworkMonitor::get(cx).act(location.clone(), action.clone());
        })
        .into(),
    );
    entries
}

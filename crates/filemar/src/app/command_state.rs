//! State of commands for menus, the command bar and the palette: whether a command can run now
//! ([`Root::command_enabled`]) and whether a toggle or choice is on ([`Root::command_checked`], a check mark).
//! The menus' and the command bar's builders read them through [`CommandStates`].

use super::Root;
use super::part::WinRead;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{Cmd, Command};
use crate::tabs::Tabs;
use crate::widgets::menu::MenuEntry;
use filemar_ui_base::color::RgbExt as _;
use gpui::{App, Context, Entity, Window};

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
        let command = Command::get(cmd);
        let mut entry = MenuEntry::item(command.text(), move |window, cx| {
            entity.update(cx, |root, cx| root.run_command(cmd, window, cx));
        })
        .shortcut(crate::commands::keymap::shortcut_label(command.id, cx))
        .enabled(self.enabled(cmd, cx));
        if let Some(on) = self.checked(cmd, cx) {
            entry = entry.checked(on);
        }
        if let Some(color) = cmd.folder_color() {
            entry = entry.dot(color.to_rgba());
        }
        entry
    }
}

impl Root {
    /// Whether `cmd` can run now: the window's rules first (the navigation pane's row, no list shown), then the
    /// part that owns it, then the item rules over the active list's selection; without a list, item commands are
    /// off.
    pub(crate) fn command_enabled(&self, cmd: Cmd, cx: &App) -> bool {
        // An item command started from the navigation pane acts on its row, whatever the tab shows.
        if let Some(on) = self.panes.pane().pane_target().and_then(|row| super::items::row_rule(cmd, row, cx)) {
            return on;
        }
        if let Some(on) = listless_enabled(&self.workspace.tabs, cmd) {
            return on;
        }
        let (part, read) = super::commands::target(self, crate::commands::owner(cmd));
        part.enabled(cmd, read, cx)
            .or_else(|| read.active_pane().and_then(|p| super::items::list_item_rule(cmd, p.read(cx).shown(cx), cx)))
            .unwrap_or(!acts_on_items(cmd))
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

/// Item and folder commands: off when nobody answered them (no list is shown; a list answers them through their
/// owners and the item rules).
fn acts_on_items(cmd: Cmd) -> bool {
    matches!(
        cmd,
        Cmd::Rename
            | Cmd::Delete
            | Cmd::DeletePermanently
            | Cmd::Cut
            | Cmd::Copy
            | Cmd::Paste
            | Cmd::PasteIntoFolder
            | Cmd::NewFolder
            | Cmd::NewTextDocument
            | Cmd::FolderColor(_)
            | Cmd::ExtractHere
            | Cmd::ExtractTo
            | Cmd::RunAsAdmin
            | Cmd::OpenWith
            | Cmd::OpenInSystemFileManager
            | Cmd::OpenInTerminal
            | Cmd::ShowMoreOptions
            | Cmd::CompressToZip
            | Cmd::CreateShortcut
            | Cmd::Open
            | Cmd::CopyTo
            | Cmd::MoveTo
            | Cmd::CopyToOtherHalf
            | Cmd::MoveToOtherHalf
            | Cmd::OpenInNewTab
            | Cmd::OpenInNewTabGroup
    )
}

/// While the active tab shows no file list (the jobs view, a shell tab): `Some(false)` for what needs a folder
/// or items (new items, the items' commands, clipboard, selection, views, zoom, sorting, filter and search,
/// the trash, the tools working on the folder, favorites, refresh).
fn listless_enabled(tabs: &Tabs, cmd: Cmd) -> Option<bool> {
    use crate::commands::{Command, Menu};
    if !tabs.strip().active_tab().is_jobs() && tabs.strip().active_tab().content().list().is_some() {
        return None;
    }
    let c = Command::get(cmd);
    let off = match (c.menu, c.group) {
        (Menu::File, 0) => matches!(cmd, Cmd::NewFolder | Cmd::NewTextDocument | Cmd::CreateShortcut),
        (Menu::File, 1..=3) => cmd != Cmd::RestartAsAdmin,
        (Menu::Edit, 1..=4) => cmd != Cmd::ClearShelf,
        (Menu::View, 0 | 3 | 4) | (Menu::Go, 2) | (Menu::Favorites, _) => true,
        _ => matches!(cmd, Cmd::Refresh | Cmd::ParentFolder | Cmd::OpenTrash | Cmd::DiskUsage | Cmd::CompareFiles),
    };
    off.then_some(false)
}

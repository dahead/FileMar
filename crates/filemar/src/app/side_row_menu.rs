//! The context menu of a navigation pane row (pinned, favorite, bookmark, user folder, drive, network location,
//! subfolder of the tree): the same file and folder commands as the list's menu, applied to the row's item instead
//! of the list's selection – open, expand, cut / copy / paste into, copy path, rename, delete, pin, favorites and
//! their order, folder color, system file manager and terminal, network and volume entries, the system's menu
//! (Windows) and Properties. Rename and Delete show their keys, which act on the highlighted row while the pane has
//! the keyboard.

use super::Root;
use crate::commands::{Cmd, Command, NO_FOLDER_COLOR};
use crate::shared::Shared;
use crate::sidebar::{Row, RowAction, SideAction};
use crate::widgets::menu::MenuEntry;
use filemar_core::folder_colors::PALETTE;
use filemar_i18n::t;
use gpui::{App, Context, WeakEntity};
use std::path::Path;

/// Builds a row menu: entries grouped, a separator between groups.
struct Entries {
    root: WeakEntity<Root>,
    /// The row the registry commands act on.
    row: Option<Row>,
    out: Vec<MenuEntry>,
    group: u8,
}

impl Entries {
    fn new(root: WeakEntity<Root>, row: Option<Row>) -> Self {
        Entries { root, row, out: Vec::new(), group: 0 }
    }

    /// The registry command `cmd` with its shortcut, run on the row like the same command on the list's selection
    /// (`Root::run_on_row`); left out when it cannot run on this row.
    fn cmd(&mut self, group: u8, cmd: Cmd, root: &Root, cx: &App) {
        if let Some(entry) = self.cmd_entry(cmd, root, cx) {
            self.push(group, entry);
        }
    }

    fn cmd_entry(&self, cmd: Cmd, root: &Root, cx: &App) -> Option<MenuEntry> {
        let row = self.row.clone()?;
        let command = Command::get(cmd);
        if !command.shown() || !root.command_enabled_on_row(cmd, &row, cx) {
            return None;
        }
        let weak = self.root.clone();
        let mut entry = MenuEntry::item(command.text(), move |window, cx| {
            let _ = weak.update(cx, |root, cx| root.run_on_row(cmd, row.clone(), window, cx));
        })
        .shortcut(crate::commands::keymap::shortcut_label(command.id, cx));
        if let Some(color) = cmd.folder_color() {
            entry = entry.dot(crate::tabs::menu::rgb(color));
        }
        Some(entry)
    }

    fn label(
        &mut self,
        group: u8,
        label: &str,
        f: impl Fn(&mut Root, &mut gpui::Window, &mut Context<Root>) + 'static,
    ) {
        let root = self.root.clone();
        self.push(
            group,
            MenuEntry::item(label.to_owned(), move |window, cx| {
                let _ = root.update(cx, |root, cx| f(root, window, cx));
            }),
        );
    }

    fn action(&mut self, group: u8, label: &str, action: SideAction) {
        self.label(group, label, move |root, window, cx| root.side_action(action.clone(), window, cx));
    }

    fn push(&mut self, group: u8, entry: MenuEntry) {
        if !self.out.is_empty() && group != self.group {
            self.out.push(MenuEntry::Separator);
        }
        self.group = group;
        self.out.push(entry);
    }
}

impl Root {
    pub(super) fn side_menu(&self, row: &Row, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        if row.tag.is_some() {
            let moves = self.move_row_entries(row, cx);
            return self.tag_menu(row, moves, cx);
        }
        if row.saved_search {
            return self.saved_search_row_menu(row, cx);
        }
        match &row.action {
            Some(RowAction::Mount(device)) => return Root::mount_entries(device, &cx.weak_entity()),
            Some(RowAction::Connect(address)) => return server_menu(address, cx),
            None => {}
        }
        let path = row.path.clone();
        let volume = Root::volume_entries(&path, &cx.weak_entity(), cx);
        let mut m = Entries::new(cx.weak_entity(), Some(row.clone()));
        let moves = self.move_row_entries(row, cx);
        if row.file {
            self.file_entries(&mut m, row, moves, cx);
        } else {
            self.folder_entries(&mut m, row, moves, cx);
        }
        // Network locations: reconnect a remembered drive, or disconnect.
        match &row.state.network {
            Some((false, Some(remote))) => {
                m.action(6, t("common.reconnect"), SideAction::Reconnect(path, remote.clone()))
            }
            Some((true, _)) => m.action(6, t("common.disconnect"), SideAction::Disconnect(path.clone())),
            _ => {}
        }
        for entry in volume {
            m.push(6, entry);
        }
        // Cloud folders: leave the account out of the pane (per provider in the settings); rsync pairs: run, edit,
        // remove.
        if let Some(tag) = row.cloud.as_ref().filter(|_| !row.sub) {
            if let Some(state) = &tag.pair {
                let sync = Command::get(Cmd::SyncNow).text();
                let can = !state.busy && self.rsync_found(cx);
                let action = SideAction::SyncPair(state.id.clone());
                let root = m.root.clone();
                m.push(
                    6,
                    MenuEntry::item(sync, move |window, cx| {
                        let _ = root.update(cx, |root, cx| root.side_action(action.clone(), window, cx));
                    })
                    .enabled(can),
                );
                m.action(6, t("cloud.edit_pair"), SideAction::EditPair(state.id.clone()));
                m.action(6, t("cloud.remove_pair"), SideAction::RemovePair(state.id.clone()));
            }
            m.action(6, t("cloud.hide_in_pane"), SideAction::HideCloud(tag.id.clone()));
        }
        m.cmd(7, Cmd::ShowMoreOptions, self, cx);
        m.cmd(7, Cmd::Properties, self, cx);
        m.out
    }

    /// A favorite file: open, show in its folder, clipboard, rename, delete, remove from the favorites, move.
    fn file_entries(&self, m: &mut Entries, row: &Row, moves: Vec<MenuEntry>, cx: &App) {
        if let Some(open) = m.cmd_entry(Cmd::Open, self, cx) {
            m.push(0, open.bold());
        }
        m.action(0, t("common.open_file_location"), SideAction::ShowInFolder(row.path.clone()));
        self.item_entries(m, cx);
        m.cmd(4, Cmd::RemoveFromFavorites, self, cx);
        moves.into_iter().for_each(|e| m.push(4, e));
    }

    /// A folder, drive or location (`moves`: its Move up / Move down).
    fn folder_entries(&self, m: &mut Entries, row: &Row, moves: Vec<MenuEntry>, cx: &App) {
        let path = &row.path;
        if let Some(open) = m.cmd_entry(Cmd::Open, self, cx) {
            m.push(0, open.bold());
        }
        m.cmd(0, Cmd::OpenInNewWindow, self, cx);
        m.push(0, self.tabs_submenu(m, path, cx));
        if self.chrome.expandable(row) {
            let open = self.chrome.sidebar.tree().is_expanded(row.section, path);
            let (section, tree_path) = (row.section, path.clone());
            m.label(0, if open { t("sidebar.collapse") } else { t("sidebar.expand") }, move |root, _, cx| {
                root.chrome.sidebar.tree_mut().toggle(section, &tree_path);
                cx.notify();
            });
        }
        if crate::archive::kind_of(path).is_trash() {
            m.label(1, Command::get(Cmd::EmptyTrash).text(), |root, window, cx| root.confirm_purge(None, window, cx));
            return;
        }
        // Drives, network locations, the user folders (Home, Documents, Desktop …) and cloud roots are not cut,
        // renamed or deleted from here, like in Explorer (their subfolders are): the commands' rules leave them out.
        self.item_entries(m, cx);
        m.cmd(4, Cmd::AddToFavorites, self, cx);
        m.cmd(4, Cmd::RemoveFromFavorites, self, cx);
        moves.into_iter().for_each(|e| m.push(4, e));
        if let Some(colors) = self.color_submenu(m, cx) {
            m.push(4, colors);
        }
        m.cmd(5, Cmd::OpenInSystemFileManager, self, cx);
        m.cmd(5, Cmd::OpenInTerminal, self, cx);
    }

    /// Cut, Copy, Paste into (folders), Copy path, Copy name, Rename, Delete.
    fn item_entries(&self, m: &mut Entries, cx: &App) {
        for cmd in [Cmd::Cut, Cmd::Copy, Cmd::PasteIntoFolder, Cmd::CopyPath, Cmd::CopyName] {
            m.cmd(2, cmd, self, cx);
        }
        m.cmd(3, Cmd::Rename, self, cx);
        m.cmd(3, Cmd::Delete, self, cx);
    }

    /// "Tabs ▸" for the row's folder: new tab, new tab group, one of the window's groups.
    fn tabs_submenu(&self, m: &Entries, path: &Path, cx: &App) -> MenuEntry {
        let paths = vec![path.to_path_buf()];
        let send: crate::tabs::menu::Send = {
            let root = m.root.clone();
            std::rc::Rc::new(move |cmd, window, cx| {
                let _ = root.update(cx, |root, cx| root.tab_cmd(cmd, window, cx));
            })
        };
        let own = [Cmd::OpenInNewTab, Cmd::OpenInNewTabGroup].into_iter().filter_map(|c| m.cmd_entry(c, self, cx));
        crate::tabs::menu::folder_tabs_menu(&self.tabs, &paths, own.collect(), &send)
    }

    /// Folder color ▸ with the palette and "No color", when the row's folder can have a color.
    fn color_submenu(&self, m: &Entries, cx: &App) -> Option<MenuEntry> {
        let colors = (0..PALETTE.len() as u8).chain([NO_FOLDER_COLOR]);
        let entries: Vec<MenuEntry> = colors.filter_map(|i| m.cmd_entry(Cmd::FolderColor(i), self, cx)).collect();
        (!entries.is_empty()).then(|| MenuEntry::submenu(t("common.folder_color"), entries))
    }

    /// A tag's row: show its items (here or in a new tab), rename it in place, edit its name and color, move it
    /// (`moves`), delete it.
    fn tag_menu(&self, row: &Row, moves: Vec<MenuEntry>, cx: &mut Context<Root>) -> Vec<MenuEntry> {
        let mut m = Entries::new(cx.weak_entity(), Some(row.clone()));
        m.action(0, Command::get(Cmd::Open).text(), SideAction::Go(row.path.clone()));
        m.action(0, Command::get(Cmd::OpenInNewTab).text(), SideAction::GoNewTab(row.path.clone()));
        let edit = row.name.to_string();
        m.cmd(1, Cmd::Rename, self, cx);
        m.label(1, t("tags.edit_tag_menu"), move |root, window, cx| root.open_tag_edit(Some(edit.clone()), window, cx));
        moves.into_iter().for_each(|e| m.push(2, e));
        let delete = MenuEntry::item(t("tags.delete_tag_menu"), {
            let (root, row) = (m.root.clone(), row.clone());
            move |window, cx| {
                let _ = root.update(cx, |root, cx| root.run_on_row(Cmd::Delete, row.clone(), window, cx));
            }
        })
        .shortcut(crate::commands::keymap::shortcut_label(Cmd::Delete, cx));
        m.push(3, delete);
        m.out
    }
}

/// A remembered server that is not connected: connect it, forget it.
fn server_menu(address: &str, cx: &mut Context<Root>) -> Vec<MenuEntry> {
    let mut m = Entries::new(cx.weak_entity(), None);
    let servers = &Shared::get(cx).settings().cloud.servers;
    let user = servers.iter().find(|s| s.address == address).map(|s| s.user.clone()).unwrap_or_default();
    m.action(0, t("common.reconnect"), SideAction::ConnectServer(address.to_owned(), user));
    m.action(1, t("connect.forget"), SideAction::ForgetServer(address.to_owned()));
    m.out
}

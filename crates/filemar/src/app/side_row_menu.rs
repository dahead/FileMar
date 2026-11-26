//! The context menu of a navigation pane row (pinned, favorite, bookmark, user folder, drive, network location,
//! subfolder of the tree): the same file and folder commands as the list's menu, applied to the row's item instead
//! of the list's selection – open, expand, cut / copy / paste into, copy path, rename, delete, pin, favorites and
//! their order, folder color, system file manager and terminal, network and volume entries, the system's menu
//! (Windows) and Properties. Rename and Delete show their keys, which act on the highlighted row while the pane has
//! the keyboard.

use super::Root;
use crate::commands::{Cmd, Command};
use crate::shared::Shared;
use crate::sidebar::{Row, Section, SideAction};
use crate::tabs::menu::TabCmd;
use crate::widgets::menu::MenuEntry;
use filemar_core::copy_path::{PathFormat, PathStyle, format_paths};
use filemar_core::file_ops::OpKind;
use filemar_core::folder_colors::PALETTE;
use filemar_core::i18n::t;
use filemar_core::virtual_folder;
use gpui::{App, BorrowAppContext as _, Context, WeakEntity, Window};
use std::path::{Path, PathBuf};

/// Builds a row menu: entries grouped, a separator between groups.
struct Entries {
    root: WeakEntity<Root>,
    out: Vec<MenuEntry>,
    group: u8,
}

impl Entries {
    /// An entry named like the registry command `cmd` (no shortcut: those act on the list's selection).
    fn cmd(&mut self, group: u8, cmd: Cmd, f: impl Fn(&mut Root, &mut Window, &mut Context<Root>) + 'static) {
        self.label(group, Command::get(cmd).text(), f);
    }

    /// Like [`Self::cmd`] with the command's shortcut (Rename, Delete: they act on the pane's highlighted row).
    fn keyed(&mut self, group: u8, cmd: Cmd, f: impl Fn(&mut Root, &mut Window, &mut Context<Root>) + 'static) {
        let root = self.root.clone();
        let entry = MenuEntry::item(Command::get(cmd).text(), move |window, cx| {
            let _ = root.update(cx, |root, cx| f(root, window, cx));
        })
        .shortcut(Command::get(cmd).shortcut_label());
        self.push(group, entry);
    }

    fn label(&mut self, group: u8, label: &str, f: impl Fn(&mut Root, &mut Window, &mut Context<Root>) + 'static) {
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
            return tag_menu(row, moves, cx);
        }
        if row.saved_search {
            return self.saved_search_row_menu(row, cx);
        }
        let path = row.path.clone();
        let volume = Root::volume_entries(&path, &cx.weak_entity(), cx);
        if virtual_folder::mount_device(&path).is_some() {
            return volume;
        }
        if let Some(address) = virtual_folder::remembered_server(&path) {
            return server_menu(address, cx);
        }
        let mut m = Entries { root: cx.weak_entity(), out: Vec::new(), group: 0 };
        let moves = self.move_row_entries(row, cx);
        let rename = self.side_can_rename(row, cx).then(|| row.clone());
        if row.file {
            self.file_entries(&mut m, row, rename, moves);
        } else {
            self.folder_entries(&mut m, row, rename, moves, cx);
        }
        // Network locations: reconnect a remembered drive, or disconnect.
        match &row.network {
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
        if !virtual_folder::is_virtual(&row.path) && !row.dim {
            let paths = vec![row.path.clone()];
            if Shared::get(cx).platform.capabilities().native_menu {
                let native = paths.clone();
                m.cmd(7, Cmd::ShowMoreOptions, move |root, window, cx| root.native_menu_for(&native, window, cx));
            }
            // Drives (and network locations) show their capacity and free space.
            let volume = !row.sub
                && !filemar_core::remote::is_remote(&row.path)
                && (row.section == Section::Drives || row.network.is_some() || row.path.parent().is_none());
            m.cmd(7, Cmd::Properties, move |root, window, cx| root.open_properties(paths.clone(), volume, window, cx));
        }
        m.out
    }

    /// A favorite file: open, show in its folder, clipboard, rename, delete, remove from the favorites, move.
    fn file_entries(&self, m: &mut Entries, row: &Row, rename: Option<Row>, moves: Vec<MenuEntry>) {
        let path = row.path.as_path();
        let open = MenuEntry::item(Command::get(Cmd::Open).text(), {
            let (root, path) = (m.root.clone(), path.to_path_buf());
            move |window, cx| {
                let _ = root.update(cx, |root, cx| root.side_action(SideAction::OpenFile(path.clone()), window, cx));
            }
        })
        .bold();
        m.push(0, open);
        m.action(0, t("common.open_file_location"), SideAction::ShowInFolder(path.to_path_buf()));
        clipboard_entries(m, path, false, true);
        rename_entry(m, 3, rename);
        delete_entry(m, path);
        m.action(4, t("common.remove_favorites"), SideAction::RemoveFavorite(path.to_path_buf()));
        moves.into_iter().for_each(|e| m.push(4, e));
    }

    /// A folder, drive or location (`rename`: the row when it can be renamed, `moves`: its Move up / Move down).
    fn folder_entries(&self, m: &mut Entries, row: &Row, rename: Option<Row>, moves: Vec<MenuEntry>, cx: &App) {
        let path = &row.path;
        let shared = Shared::get(cx);
        let open = {
            let (root, path) = (m.root.clone(), path.clone());
            MenuEntry::item(Command::get(Cmd::Open).text(), move |window, cx| {
                let _ = root.update(cx, |root, cx| root.side_action(SideAction::Go(path.clone()), window, cx));
            })
            .bold()
        };
        m.push(0, open);
        m.action(0, Command::get(Cmd::OpenInNewWindow).text(), SideAction::NewWindow(path.clone()));
        m.push(0, self.tabs_submenu(&m.root, path));
        if self.expandable(row) {
            let open = self.chrome.sidebar.tree.is_expanded(row.section, path);
            let (section, tree_path) = (row.section, path.clone());
            m.label(0, if open { t("sidebar.collapse") } else { t("sidebar.expand") }, move |root, _, cx| {
                root.chrome.sidebar.tree.toggle(section, &tree_path);
                cx.notify();
            });
        }
        if virtual_folder::is_trash(path) {
            m.cmd(1, Cmd::EmptyTrash, |root, window, cx| root.confirm_purge(None, window, cx));
            return;
        }
        if virtual_folder::is_virtual(path) || row.dim {
            return;
        }
        // Drives, network locations, the user folders (Home, Documents, Desktop …) and cloud roots are not cut,
        // renamed or deleted from here, like in Explorer (their subfolders are).
        let movable = super::side_rename::side_item_movable(row);
        clipboard_entries(m, path, true, movable);
        rename_entry(m, 3, rename);
        if movable {
            delete_entry(m, path);
        }
        let case = shared.platform.path_case();
        let favorite =
            filemar_core::places::Favorites::contains_path(&shared.settings.favorites, &path.to_string_lossy(), case);
        if favorite {
            m.action(4, t("common.remove_favorites"), SideAction::RemoveFavorite(path.clone()));
        } else {
            m.action(4, Command::get(Cmd::AddToFavorites).text(), SideAction::AddFavorite(path.clone()));
        }
        moves.into_iter().for_each(|e| m.push(4, e));
        if filemar_core::remote::is_remote(path) {
            return; // no folder colors, file manager or terminal for a server's folders
        }
        m.push(4, color_submenu(&m.root, path));
        let (fm, terminal) = (path.clone(), path.clone());
        m.cmd(5, Cmd::OpenInSystemFileManager, move |root, _, cx| root.open_folder_externally(fm.clone(), cx));
        m.cmd(5, Cmd::OpenInTerminal, move |root, _, cx| root.terminal_at(terminal.clone(), cx));
    }
}

impl Root {
    /// "Tabs ▸" for the row's folder: new tab, new tab group, one of the window's groups.
    fn tabs_submenu(&self, root: &WeakEntity<Root>, path: &Path) -> MenuEntry {
        let paths = vec![path.to_path_buf()];
        let send: crate::tabs::menu::Send = {
            let root = root.clone();
            std::rc::Rc::new(move |cmd, window, cx| {
                let _ = root.update(cx, |root, cx| root.tab_cmd(cmd, window, cx));
            })
        };
        let new_tab = {
            let (root, path) = (root.clone(), path.to_path_buf());
            MenuEntry::item(Command::get(Cmd::OpenInNewTab).text(), move |window, cx| {
                let _ = root.update(cx, |root, cx| root.side_action(SideAction::GoNewTab(path.clone()), window, cx));
            })
        };
        let new_group = {
            let (send, cmd) = (send.clone(), TabCmd::OpenInGroup(paths.clone(), None));
            MenuEntry::item(Command::get(Cmd::OpenInNewTabGroup).text(), move |window, cx| {
                send(cmd.clone(), window, cx)
            })
        };
        crate::tabs::menu::folder_tabs_menu(&self.tabs, &paths, vec![new_tab, new_group], &send)
    }
}

/// Cut (when `movable`), Copy, Paste into (folders), Copy path and Copy name.
fn clipboard_entries(m: &mut Entries, path: &Path, folder: bool, movable: bool) {
    let paths = vec![path.to_path_buf()];
    let shown = path.parent().map_or_else(|| path.to_path_buf(), Path::to_path_buf);
    if movable {
        let (p, s) = (paths.clone(), shown.clone());
        m.cmd(2, Cmd::Cut, move |root, window, cx| root.put_on_clipboard(p.clone(), true, s.clone(), window, cx));
    }
    let (p, s) = (paths, shown);
    m.cmd(2, Cmd::Copy, move |root, window, cx| root.put_on_clipboard(p.clone(), false, s.clone(), window, cx));
    if folder {
        let into = path.to_path_buf();
        m.cmd(2, Cmd::PasteIntoFolder, move |root, window, cx| root.paste(Some(into.clone()), window, cx));
    }
    let full = path.to_path_buf();
    m.cmd(2, Cmd::CopyPath, move |_, _, cx| copy_path(&full, PathFormat::Full, cx));
    let target = path.to_path_buf();
    m.cmd(2, Cmd::CopyName, move |_, _, cx| copy_path(&target, PathFormat::Name, cx));
}

/// Rename: the row's name turns into a text field (`row`: the row when it can be renamed).
fn rename_entry(m: &mut Entries, group: u8, row: Option<Row>) {
    if let Some(row) = row {
        m.keyed(group, Cmd::Rename, move |root, window, cx| root.start_side_rename(&row, window, cx));
    }
}

/// Delete: moves the item to the trash (undoable, like Del in the list).
fn delete_entry(m: &mut Entries, path: &Path) {
    let paths = vec![path.to_path_buf()];
    m.keyed(3, Cmd::Delete, move |root, _, cx| {
        let id = root.id.clone();
        crate::ops::start(OpKind::Trash, paths.clone(), None, &id, cx);
    });
}

fn copy_path(path: &Path, format: PathFormat, cx: &mut App) {
    let text = format_paths([path.to_string_lossy().as_ref()], format, PathStyle::native());
    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
}

/// Folder color ▸ with the palette and "No color".
fn color_submenu(root: &WeakEntity<Root>, path: &Path) -> MenuEntry {
    let colors = PALETTE.iter().map(|(name, rgb)| (t(name), Some(*rgb))).chain([(t("common.no_color"), None)]);
    let entries = colors
        .map(|(label, color)| {
            let path: PathBuf = path.to_path_buf();
            let root = root.clone();
            let entry = MenuEntry::item(label, move |_, cx| {
                cx.update_global::<Shared, _>(|s, _| {
                    s.settings.folder_colors.set(&path, color);
                    s.save_settings();
                });
                let _ = root.update(cx, |_, cx| cx.notify());
            });
            match color {
                Some(c) => entry.dot(crate::tabs::menu::rgb(c)),
                None => entry,
            }
        })
        .collect();
    MenuEntry::submenu(t("common.folder_color"), entries)
}

/// A remembered server that is not connected: connect it, forget it.
fn server_menu(address: &str, cx: &mut Context<Root>) -> Vec<MenuEntry> {
    let mut m = Entries { root: cx.weak_entity(), out: Vec::new(), group: 0 };
    let servers = &Shared::get(cx).settings.cloud.servers;
    let user = servers.iter().find(|s| s.address == address).map(|s| s.user.clone()).unwrap_or_default();
    m.action(0, t("common.reconnect"), SideAction::ConnectServer(address.to_owned(), user));
    m.action(1, t("connect.forget"), SideAction::ForgetServer(address.to_owned()));
    m.out
}

/// A tag's row: show its items (here or in a new tab), rename it in place, edit its name and color, move it
/// (`moves`), delete it.
fn tag_menu(row: &Row, moves: Vec<MenuEntry>, cx: &mut Context<Root>) -> Vec<MenuEntry> {
    let mut m = Entries { root: cx.weak_entity(), out: Vec::new(), group: 0 };
    m.action(0, Command::get(Cmd::Open).text(), SideAction::Go(row.path.clone()));
    m.action(0, Command::get(Cmd::OpenInNewTab).text(), SideAction::GoNewTab(row.path.clone()));
    let name = row.name.to_string();
    let edit = name.clone();
    rename_entry(&mut m, 1, Some(row.clone()));
    m.label(1, t("tags.edit_tag_menu"), move |root, window, cx| root.open_tag_edit(Some(edit.clone()), window, cx));
    moves.into_iter().for_each(|e| m.push(2, e));
    let delete = MenuEntry::item(t("tags.delete_tag_menu"), {
        let root = m.root.clone();
        move |window, cx| {
            let _ = root.update(cx, |root, cx| root.ask_delete_tag(&name, window, cx));
        }
    })
    .shortcut(Command::get(Cmd::Delete).shortcut_label());
    m.push(3, delete);
    m.out
}

//! The context menu of a navigation pane row (pinned, favorite, bookmark, user folder, drive, network location,
//! subfolder of the tree): the same file and folder commands as the list's menu, applied to the row's item instead
//! of the list's selection – open, expand, cut / copy / paste into, copy path, delete, pin, favorites, folder color,
//! system file manager and terminal, network and volume entries, the system's menu (Windows) and Properties.

use super::Root;
use crate::commands::{Cmd, Command};
use crate::shared::Shared;
use crate::sidebar::{Row, Section, SideAction};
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
        if crate::sidebar::PluginRow::favorite(row) {
            return self.node_favorite_menu(row, cx);
        }
        let path = row.path.clone();
        let volume = Root::volume_entries(&path, &cx.weak_entity(), cx);
        if virtual_folder::mount_device(&path).is_some() {
            return volume;
        }
        let mut m = Entries { root: cx.weak_entity(), out: Vec::new(), group: 0 };
        if row.file {
            self.file_entries(&mut m, &path);
        } else {
            self.folder_entries(&mut m, row, cx);
        }
        // Network locations: reconnect a remembered drive, or disconnect.
        match &row.network {
            Some((false, Some(remote))) => m.action(6, t("Reconnect"), SideAction::Reconnect(path, remote.clone())),
            Some((true, _)) => m.action(6, t("Disconnect"), SideAction::Disconnect(path.clone())),
            _ => {}
        }
        for entry in volume {
            m.push(6, entry);
        }
        // An entry of a plugin's section: that plugin's entries for its own entries.
        if let Some(entry) = &row.plugin {
            let on = super::plugin_glue::Target {
                folder: row.path.parent().map_or_else(|| row.path.clone(), Path::to_path_buf),
                selection: vec![row.path.clone()],
            };
            // A node of the plugin's: its entries for the node's type; else its entries for its own entries.
            let types = [entry.node_type.as_deref().unwrap_or("")];
            let target = match entry.node_type {
                Some(_) => crate::plugins::registry::MenuTarget::Nodes { plugin: &entry.plugin, types: &types },
                None => crate::plugins::registry::MenuTarget::OwnEntry(&entry.plugin),
            };
            for entry in super::plugin_glue::menu_entries(&m.root, target, Some(on), cx) {
                m.push(5, entry);
            }
        }
        if !virtual_folder::is_virtual(&row.path) && !row.dim {
            use crate::plugins::registry::MenuTarget;
            let drive = !row.sub && (row.section == Section::Drives || row.network.is_some());
            let kind = row.kind.map_or(0, crate::plugins::view::drive_flag);
            let target = if drive { MenuTarget::Drive(kind) } else { MenuTarget::Sidebar };
            let on = super::plugin_glue::Target {
                folder: row.path.parent().map_or_else(|| row.path.clone(), Path::to_path_buf),
                selection: vec![row.path.clone()],
            };
            for entry in super::plugin_glue::menu_entries(&m.root, target, Some(on), cx) {
                m.push(6, entry);
            }
        }
        if !virtual_folder::is_virtual(&row.path) && !row.dim {
            let paths = vec![row.path.clone()];
            if Shared::get(cx).platform.capabilities().native_menu {
                let native = paths.clone();
                m.cmd(7, Cmd::ShowMoreOptions, move |root, window, cx| root.native_menu_for(&native, window, cx));
            }
            // Drives (and network locations) show their capacity and free space.
            let volume =
                !row.sub && (row.section == Section::Drives || row.network.is_some() || row.path.parent().is_none());
            m.cmd(7, Cmd::Properties, move |root, window, cx| root.open_properties(paths.clone(), volume, window, cx));
        }
        m.out
    }

    /// A favorite file: open, show in its folder, clipboard, delete, remove from the favorites.
    fn file_entries(&self, m: &mut Entries, path: &Path) {
        let open = MenuEntry::item(Command::get(Cmd::Open).text(), {
            let (root, path) = (m.root.clone(), path.to_path_buf());
            move |window, cx| {
                let _ = root.update(cx, |root, cx| root.side_action(SideAction::OpenFile(path.clone()), window, cx));
            }
        })
        .bold();
        m.push(0, open);
        m.action(0, t("Open file location"), SideAction::ShowInFolder(path.to_path_buf()));
        clipboard_entries(m, path, false, true);
        delete_entry(m, path);
        m.action(4, t("Remove from favorites"), SideAction::RemoveFavoriteFile(path.to_path_buf()));
    }

    /// A folder, drive or location.
    fn folder_entries(&self, m: &mut Entries, row: &Row, cx: &App) {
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
        m.action(0, Command::get(Cmd::OpenInNewTab).text(), SideAction::GoNewTab(path.clone()));
        m.action(0, Command::get(Cmd::OpenInNewWindow).text(), SideAction::NewWindow(path.clone()));
        if self.expandable(row) {
            let open = self.chrome.sidebar.tree.is_expanded(row.section, path);
            let (section, tree_path) = (row.section, path.clone());
            m.label(0, if open { t("Collapse") } else { t("Expand") }, move |root, _, cx| {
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
        // Drives, network locations, the user folders (Home, Documents, Desktop …) and cloud roots are not cut or
        // deleted from here, like in Explorer (their subfolders are).
        let fixed = matches!(row.section, Section::Drives | Section::QuickAccess | Section::Cloud);
        let movable = path.parent().is_some() && (row.sub || (row.network.is_none() && !fixed));
        clipboard_entries(m, path, true, movable);
        if movable {
            delete_entry(m, path);
        }
        let case = shared.platform.path_case();
        let system = shared.pins.active();
        let pinned = if system {
            shared.pins.contains(path, case)
        } else {
            shared.settings.pinned_folders.iter().any(|x| case.eq(x, &path.to_string_lossy()))
        };
        let pin = match (pinned, system) {
            (true, true) => (t("Unpin from Quick access"), SideAction::Unpin(path.clone())),
            (true, false) => (t("Unpin from navigation pane"), SideAction::Unpin(path.clone())),
            (false, true) => (t("Pin to Quick access"), SideAction::Pin(path.clone())),
            (false, false) => (t("Pin to navigation pane"), SideAction::Pin(path.clone())),
        };
        m.action(4, pin.0, pin.1);
        let favorite = shared.settings.favorites.iter().any(|f| case.eq(f, &path.to_string_lossy()));
        if favorite {
            m.action(4, t("Remove from favorites"), SideAction::RemoveFavorite(path.clone()));
        } else {
            let added = path.to_string_lossy().into_owned();
            m.cmd(4, Cmd::AddToFavorites, move |_, _, cx| {
                cx.update_global::<Shared, _>(|s, _| {
                    let case = s.platform.path_case();
                    filemar_core::history::FolderList::add_folder(&mut s.settings.favorites, &added, case);
                    s.save_settings();
                });
            });
        }
        m.push(4, color_submenu(&m.root, path));
        let (fm, terminal) = (path.clone(), path.clone());
        m.cmd(5, Cmd::OpenInSystemFileManager, move |root, _, cx| root.open_folder_externally(fm.clone(), cx));
        m.cmd(5, Cmd::OpenInTerminal, move |root, _, cx| root.terminal_at(terminal.clone(), cx));
    }
}

/// Cut (when `movable`), Copy, Paste into (folders), Copy path and Copy path as.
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
        m.cmd(2, Cmd::PasteIntoFolder, move |root, window, cx| root.paste(Some(into.clone()), None, window, cx));
    }
    let full = path.to_path_buf();
    m.cmd(2, Cmd::CopyPath, move |_, _, cx| copy_path(&full, PathFormat::Full, cx));
    let entries = crate::commands::COMMANDS
        .iter()
        .filter(|c| c.shown() && c.submenu == Some("Copy path as"))
        .filter_map(|c| match c.id {
            Cmd::CopyPathAs(format) => {
                let target = path.to_path_buf();
                Some(MenuEntry::item(c.text(), move |_, cx| copy_path(&target, format, cx)))
            }
            _ => None,
        })
        .collect();
    m.push(2, MenuEntry::Submenu { label: t("Copy path as").into(), entries });
}

/// Delete: moves the item to the trash (undoable, like Del in the list).
fn delete_entry(m: &mut Entries, path: &Path) {
    let paths = vec![path.to_path_buf()];
    m.cmd(3, Cmd::Delete, move |root, _, cx| {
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
    let colors = PALETTE.iter().map(|(name, rgb)| (t(name), Some(*rgb))).chain([(t("No color"), None)]);
    let entries = colors
        .map(|(label, color)| {
            let path: PathBuf = path.to_path_buf();
            let root = root.clone();
            MenuEntry::item(label, move |_, cx| {
                cx.update_global::<Shared, _>(|s, _| {
                    s.settings.folder_colors.set(&path, color);
                    s.save_settings();
                });
                let _ = root.update(cx, |_, cx| cx.notify());
            })
        })
        .collect();
    MenuEntry::Submenu { label: t("Folder color").into(), entries }
}

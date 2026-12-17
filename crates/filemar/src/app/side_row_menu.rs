//! The context menu of a navigation pane row (pinned, favorite, bookmark, user folder, drive, network location,
//! subfolder of the tree): the same file and folder commands as the list's menu, applied to the row's item instead
//! of the list's selection – open, expand, cut / copy / paste into, copy path, rename, delete, pin, favorites and
//! their order, folder color, system file manager and terminal, network and volume entries, the system's menu
//! (Windows) and Properties. Rename and Delete show their keys, which act on the highlighted row while the pane has
//! the keyboard.

use super::Root;
use super::file_ops;
use super::item_actions;
use super::nav_pane;
use super::nav_pane::NavPane;
use super::part::{WinRead, WindowRequest};
use super::side_drag::move_row_entries;
use super::volumes;
use super::workspace;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{Cmd, Command};
use crate::sidebar::{NetLink, Row, RowKind, RowNetwork, SideAction};
use crate::widgets::menu::MenuEntry;
use filemar_core::folder_colors::PaletteColor;
use filemar_fs::path::{ItemPath, Place};
use filemar_fs::server::ServerAddress;
use filemar_fs::tags::TagId;
use filemar_i18n::t;
use filemar_ui_base::color::RgbExt as _;
use gpui::{App, Context, WeakEntity, Window};

/// Builds a row menu: entries grouped, a separator between groups.
struct Entries<'a> {
    root: WeakEntity<Root>,
    /// What the window holds besides (the other half, for the commands' rules).
    read: WinRead<'a>,
    /// The row the registry commands act on.
    row: Option<Row>,
    out: Vec<MenuEntry>,
    group: u8,
}

impl<'a> Entries<'a> {
    fn new(root: WeakEntity<Root>, read: WinRead<'a>, row: Option<Row>) -> Self {
        Entries { root, read, row, out: Vec::new(), group: 0 }
    }

    /// The registry command `cmd` with its shortcut, run on the row like the same command on the list's selection
    /// (`WindowRequest::RunOnRow`); left out when it cannot run on this row.
    fn cmd(&mut self, group: u8, cmd: Cmd, cx: &App) {
        if let Some(entry) = self.cmd_entry(cmd, cx) {
            self.push(group, entry);
        }
    }

    /// Every command a row's menu offers has a rule for rows (`items::row_rule`), so the window's other rules are
    /// never asked here.
    fn cmd_entry(&self, cmd: Cmd, cx: &App) -> Option<MenuEntry> {
        let row = self.row.clone()?;
        let command = Command::get(cmd);
        if !command.shown() || !super::items::row_rule(cmd, &row, self.read, cx).unwrap_or(false) {
            return None;
        }
        let weak = self.root.clone();
        let run = move |window: &mut Window, cx: &mut App| {
            let _ = weak.update(cx, |root, cx| root.ask(WindowRequest::RunOnRow(cmd, row.clone()), window, cx));
        };
        let mut entry = crate::command_menu::item(command, run, cx);
        if let Some(color) = cmd.folder_color() {
            entry = entry.dot(color.to_rgba());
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
        self.label(group, label, move |root, window, cx| {
            root.with_part(nav_pane::at, window, cx, |p, wcx| p.act(action.clone(), wcx))
        });
    }

    fn push(&mut self, group: u8, entry: MenuEntry) {
        if !self.out.is_empty() && group != self.group {
            self.out.push(MenuEntry::Separator);
        }
        self.group = group;
        self.out.push(entry);
    }

    /// A favorite file: open, show in its folder, clipboard, rename, delete, remove from the favorites, move.
    fn file_entries(&mut self, file: &ItemPath, moves: Vec<MenuEntry>, cx: &App) {
        if let Some(open) = self.cmd_entry(Cmd::Open, cx) {
            self.push(0, open.bold());
        }
        self.action(0, t("common.open_file_location"), SideAction::ShowInFolder(file.clone()));
        self.item_entries(cx);
        self.cmd(4, Cmd::RemoveFromFavorites, cx);
        moves.into_iter().for_each(|e| self.push(4, e));
    }

    /// A folder, drive or location (`moves`: its Move up / Move down).
    fn folder_entries(
        &mut self,
        pane: &NavPane,
        (row, place): (&Row, &Place),
        moves: Vec<MenuEntry>,
        read: WinRead<'_>,
        cx: &App,
    ) {
        if let Some(open) = self.cmd_entry(Cmd::Open, cx) {
            self.push(0, open.bold());
        }
        self.cmd(0, Cmd::OpenInNewWindow, cx);
        let tabs = self.tabs_submenu(place, read, cx);
        self.push(0, tabs);
        if let Some(folder) = row.local_folder().filter(|_| pane.expandable(row)) {
            let open = pane.sidebar.tree().is_expanded(row.section, folder);
            let (section, tree_path) = (row.section, folder.clone());
            self.label(0, if open { t("sidebar.collapse") } else { t("sidebar.expand") }, move |root, window, cx| {
                root.with_part(nav_pane::at, window, cx, |pane, wcx| {
                    pane.sidebar.tree_mut().toggle(section, &tree_path);
                    wcx.request(WindowRequest::Notify);
                });
            });
        }
        if *place == Place::Trash {
            self.label(1, Command::get(Cmd::EmptyTrash).text(), |root, window, cx| {
                root.with_part(file_ops::at, window, cx, |_, wcx| {
                    super::trash::confirm_purge(filemar_platform::PurgeScope::All, Vec::new(), wcx)
                })
            });
            return;
        }
        // Drives, network locations, the user folders (Home, Documents, Desktop …) and cloud roots are not cut,
        // renamed or deleted from here, like in Explorer (their subfolders are): the commands' rules leave them out.
        self.item_entries(cx);
        self.cmd(4, Cmd::AddToFavorites, cx);
        self.cmd(4, Cmd::RemoveFromFavorites, cx);
        moves.into_iter().for_each(|e| self.push(4, e));
        if let Some(colors) = self.color_submenu(cx) {
            self.push(4, colors);
        }
        self.cmd(5, Cmd::OpenInSystemFileManager, cx);
        self.cmd(5, Cmd::OpenInTerminal, cx);
    }

    /// Cut, Copy, Paste into (folders), Copy path, Copy name, Rename, Delete.
    fn item_entries(&mut self, cx: &App) {
        for cmd in [Cmd::Cut, Cmd::Copy, Cmd::PasteIntoFolder, Cmd::CopyPath, Cmd::CopyName] {
            self.cmd(2, cmd, cx);
        }
        self.cmd(3, Cmd::Rename, cx);
        self.cmd(3, Cmd::Delete, cx);
    }

    /// "Tabs ▸" for the row's folder: new tab, new tab group, one of the window's groups.
    fn tabs_submenu(&self, place: &Place, read: WinRead<'_>, cx: &App) -> MenuEntry {
        let send: crate::tabs::menu::Send = {
            let root = self.root.clone();
            std::rc::Rc::new(move |cmd, window, cx| {
                let _ =
                    root.update(cx, |root, cx| root.with_part(workspace::at, window, cx, |w, wcx| w.tab_cmd(cmd, wcx)));
            })
        };
        let own = [Cmd::OpenInNewTab, Cmd::OpenInNewTabGroup].into_iter().filter_map(|c| self.cmd_entry(c, cx));
        crate::tabs::menu::folder_tabs_menu(read.tabs(), vec![place.clone()], own.collect(), &send)
    }

    /// Folder color ▸ with the palette, "Custom color…" and "No color", when the row's folder can have a color.
    fn color_submenu(&self, cx: &App) -> Option<MenuEntry> {
        let palette = PaletteColor::ALL.map(|c| Cmd::FolderColor(Some(c)));
        let cmds = palette.into_iter().chain([Cmd::PickFolderColor, Cmd::FolderColor(None)]);
        let entries: Vec<MenuEntry> = cmds.filter_map(|cmd| self.cmd_entry(cmd, cx)).collect();
        (!entries.is_empty()).then(|| MenuEntry::submenu(t("common.folder_color"), entries))
    }
}

/// The menu of `row` in `pane` (`read`: the window's tabs, for "Tabs ▸").
pub(super) fn row_menu(pane: &NavPane, row: &Row, read: WinRead<'_>, cx: &mut Context<Root>) -> Vec<MenuEntry> {
    let moves = move_row_entries(&pane.sidebar, row, cx);
    if let Some(tag) = row.tag() {
        return tag_menu(row, tag, moves, read, cx);
    }
    if let Some(id) = row.saved_search() {
        return super::saved_searches::row_menu(row, id, moves, cx);
    }
    let mut m = Entries::new(cx.weak_entity(), read, Some(row.clone()));
    match (&row.kind, row.place()) {
        (RowKind::Mount(device), _) => return volumes::mount_entries(device, &cx.weak_entity()),
        (RowKind::Connect(address), _) => return server_menu(address, read, cx),
        (RowKind::File(file), _) => m.file_entries(file, moves, cx),
        (_, Some(place)) => m.folder_entries(pane, (row, &place), moves, read, cx),
        // A sync pair whose folder is not entered yet has only the pair's entries.
        (_, None) => {}
    }
    // Network locations: reconnect a remembered drive, or disconnect.
    match (&row.state.network, row.place()) {
        (Some(RowNetwork { link: NetLink::Disconnected, source: Some(source) }), Some(Place::Folder(path))) => {
            m.action(6, t("common.reconnect"), SideAction::Reconnect(path, (**source).clone()))
        }
        (Some(RowNetwork { link: NetLink::Connected, .. }), Some(place)) => {
            m.action(6, t("common.disconnect"), SideAction::Disconnect(place))
        }
        _ => {}
    }
    let volume = row.local_folder().map(|f| volumes::volume_entries(f, &cx.weak_entity(), cx)).unwrap_or_default();
    for entry in volume {
        m.push(6, entry);
    }
    // Cloud folders: leave the account out of the pane (per provider in the settings); rsync pairs: run, edit,
    // remove.
    if let Some((_, id)) = row.cloud_id() {
        if let Some(state) = row.pair() {
            let sync = Command::get(Cmd::SyncNow).text();
            let can = !state.busy && super::sync::rsync_found(cx);
            let action = SideAction::SyncPair(state.id);
            let root = m.root.clone();
            m.push(
                6,
                MenuEntry::item(sync, move |window, cx| {
                    let _ = root.update(cx, |root, cx| {
                        root.with_part(nav_pane::at, window, cx, |p, wcx| p.act(action.clone(), wcx))
                    });
                })
                .enabled(can),
            );
            m.action(6, t("cloud.edit_pair"), SideAction::EditPair(state.id));
            m.action(6, t("cloud.remove_pair"), SideAction::RemovePair(state.id));
        }
        m.action(6, t("cloud.hide_in_pane"), SideAction::HideCloud(id));
    }
    m.cmd(7, Cmd::ShowMoreOptions, cx);
    m.cmd(7, Cmd::Properties, cx);
    m.out
}

/// A tag's row: show its items (here or in a new tab), rename it in place, edit its name and color, move it
/// (`moves`), delete it.
fn tag_menu(
    row: &Row,
    tag: &TagId,
    moves: Vec<MenuEntry>,
    read: WinRead<'_>,
    cx: &mut Context<Root>,
) -> Vec<MenuEntry> {
    let mut m = Entries::new(cx.weak_entity(), read, Some(row.clone()));
    if let Some(place) = row.place() {
        m.action(0, Command::get(Cmd::Open).text(), SideAction::Go(place.clone()));
        m.action(0, Command::get(Cmd::OpenInNewTab).text(), SideAction::GoNewTab(place.clone()));
    }
    let edit = tag.clone();
    m.cmd(1, Cmd::Rename, cx);
    m.label(1, t("tags.edit_tag_menu"), move |root, window, cx| {
        let edit = edit.clone();
        root.with_part(item_actions::at, window, cx, |_, wcx| super::tagging::edit_tag(Some(edit), wcx))
    });
    moves.into_iter().for_each(|e| m.push(2, e));
    let delete = MenuEntry::item(t("tags.delete_tag_menu"), {
        let (root, row) = (m.root.clone(), row.clone());
        move |window, cx| {
            let _ = root.update(cx, |root, cx| root.ask(WindowRequest::RunOnRow(Cmd::Delete, row.clone()), window, cx));
        }
    })
    .shortcut(crate::commands::keymap::applying(Cmd::Delete, cx));
    m.push(3, delete);
    m.out
}

/// A remembered server that is not connected: connect it, forget it.
fn server_menu(address: &ServerAddress, read: WinRead<'_>, cx: &mut Context<Root>) -> Vec<MenuEntry> {
    let mut m = Entries::new(cx.weak_entity(), read, None);
    let user = SettingsStore::read(cx).tools.cloud.remembered_server(address).and_then(|s| s.user.clone());
    m.action(0, t("common.reconnect"), SideAction::ConnectServer(address.clone(), user));
    m.action(1, t("connect.forget"), SideAction::ForgetServer(address.clone()));
    m.out
}

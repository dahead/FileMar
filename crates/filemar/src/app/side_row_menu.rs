//! The context menu of a navigation pane row (favorite, user folder, drive, network location, subfolder of the tree,
//! favorite file): the list's item menu (module `context_menu`, in its layout Classic or Modern) acting on the row's
//! item instead of the list's selection, with the row's own entries – expand or collapse, show a favorite file in
//! its folder, the favorites' order, the system's file manager, network, volume, cloud and sync pair entries,
//! emptying the trash. Tags, saved searches, mounts and remembered servers keep small menus of their own. Rename and
//! Delete show their keys, which act on the highlighted row while the pane has the keyboard.

use super::Root;
use super::file_ops;
use super::item_actions;
use super::menu_target::RowEntries;
use super::nav_pane;
use super::nav_pane::NavPane;
use super::part::{WinRead, WindowRequest};
use super::side_drag::move_row_entries;
use super::volumes;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{Cmd, Command};
use crate::sidebar::{NetLink, Row, RowKind, RowNetwork, SideAction};
use filemar_fs::path::Place;
use filemar_fs::server::ServerAddress;
use filemar_fs::tags::TagId;
use filemar_i18n::t;
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::keys::AsKeystroke;
use gpui::{App, Context, WeakEntity, Window};
use gpui_popup_menu::{MenuEntry, MenuItem};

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
        Some(entry.into())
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
            MenuItem::new(label.to_owned(), move |window, cx| {
                let _ = root.update(cx, |root, cx| f(root, window, cx));
            })
            .into(),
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

    /// The entries built, for one of the item menu's places.
    fn done(self) -> Vec<MenuEntry> {
        self.out
    }
}

/// The menu of `row` in `pane` (`read`: what the window holds besides, the window's tabs for "Open in ▸" among it): a
/// folder, drive, location or favorite file gets the list's item menu acting on the row, with the row's own entries.
pub(super) fn row_menu(pane: &NavPane, row: &Row, read: WinRead<'_>, cx: &mut Context<Root>) -> Vec<MenuEntry> {
    let marks = move_row_entries(&pane.sidebar, row, cx);
    if let Some(tag) = row.tag() {
        return tag_menu(row, tag, marks, read, cx);
    }
    if let Some(id) = row.saved_search() {
        return super::saved_searches::row_menu(row, id, marks, cx);
    }
    let (root, own_row) = (cx.weak_entity(), Some(row.clone()));
    let (mut open, mut place) = (Entries::new(root.clone(), read, own_row.clone()), Entries::new(root, read, own_row));
    match (&row.kind, row.place()) {
        (RowKind::Mount(device), _) => return volumes::mount_entries(device, &cx.weak_entity()),
        (RowKind::Connect(address), _) => return server_menu(address, read, cx),
        (RowKind::File(file), _) => {
            open.action(0, t("common.open_file_location"), SideAction::ShowInFolder(file.clone()))
        }
        (_, Some(place_of_row)) => {
            expand_entry(&mut open, pane, row);
            if place_of_row == Place::Trash {
                place.label(0, Command::get(Cmd::EmptyTrash).text(), |root, window, cx| {
                    root.with_part(file_ops::at, window, cx, |_, wcx| {
                        super::trash::confirm_purge(filemar_platform::PurgeScope::All, Vec::new(), wcx)
                    })
                });
            }
            place.cmd(0, Cmd::OpenInSystemFileManager, cx);
        }
        // A sync pair whose folder is not entered yet has only the pair's entries.
        (_, None) => {}
    }
    place_entries(&mut place, row, cx);
    if row.place().is_none() && !row.is_file() {
        return place.done();
    }
    let open_with = row.local_folder().map(|folder| super::item_actions::folder_open_with_menu(folder.as_path(), cx));
    let own = RowEntries { open: open.done(), marks, place: place.done() };
    super::context_menu::row_item_menu(row, read, own, open_with, cx.entity(), cx)
}

/// "Expand" or "Collapse" for a row whose folder has subfolders the pane can show.
fn expand_entry(m: &mut Entries<'_>, pane: &NavPane, row: &Row) {
    let Some(folder) = row.local_folder().filter(|_| pane.expandable(row)) else { return };
    let open = pane.sidebar.tree().is_expanded(row.section, folder);
    let (section, tree_path) = (row.section, folder.clone());
    m.label(0, if open { t("sidebar.collapse") } else { t("sidebar.expand") }, move |root, window, cx| {
        root.with_part(nav_pane::at, window, cx, |pane, wcx| {
            pane.sidebar.tree_mut().toggle(section, &tree_path);
            wcx.request(WindowRequest::Notify);
        });
    });
}

/// A row's entries for its place: reconnect or disconnect a network location, the drive's entries, a cloud
/// folder's and an rsync pair's.
fn place_entries(m: &mut Entries<'_>, row: &Row, cx: &mut Context<Root>) {
    // Network locations: reconnect a remembered drive, or disconnect.
    match (&row.state.network, row.place()) {
        (Some(RowNetwork { link: NetLink::Disconnected, source: Some(source) }), Some(Place::Folder(path))) => {
            m.action(1, t("common.reconnect"), SideAction::Reconnect(path, (**source).clone()))
        }
        (Some(RowNetwork { link: NetLink::Connected, .. }), Some(place)) => {
            m.action(1, t("common.disconnect"), SideAction::Disconnect(place))
        }
        _ => {}
    }
    let volume = row.local_folder().map(|f| volumes::volume_entries(f, &cx.weak_entity(), cx)).unwrap_or_default();
    for entry in volume {
        m.push(1, entry);
    }
    // Cloud folders: leave the account out of the pane (per provider in the settings); rsync pairs: run, edit,
    // remove.
    if let Some(entry) = row.cloud_entry() {
        if let Some(state) = row.pair() {
            let sync = Command::get(Cmd::SyncNow).text();
            let can = !state.busy && super::sync::rsync_found(cx);
            let action = SideAction::SyncPair(state.id);
            let root = m.root.clone();
            m.push(
                2,
                MenuItem::new(sync, move |window, cx| {
                    let _ = root.update(cx, |root, cx| {
                        root.with_part(nav_pane::at, window, cx, |p, wcx| p.act(action.clone(), wcx))
                    });
                })
                .enabled(can)
                .into(),
            );
            m.action(2, t("cloud.edit_pair"), SideAction::EditPair(state.id));
            m.action(2, t("cloud.remove_pair"), SideAction::RemovePair(state.id));
        }
        m.action(2, t("cloud.hide_in_pane"), SideAction::HideCloud(entry));
    }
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
    let delete = MenuItem::new(t("tags.delete_tag_menu"), {
        let (root, row) = (m.root.clone(), row.clone());
        move |window, cx| {
            let _ = root.update(cx, |root, cx| root.ask(WindowRequest::RunOnRow(Cmd::Delete, row.clone()), window, cx));
        }
    })
    .shortcut(crate::commands::keymap::applying(Cmd::Delete, cx).map(AsKeystroke::keystroke))
    .into();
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

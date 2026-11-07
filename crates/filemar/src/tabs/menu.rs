//! Tab and group commands ([`TabCmd`]) – from the context menus of tabs and group chips, the tab bar and the
//! keyboard – and the context menus themselves. Commands are collected during the frame and applied afterwards,
//! so tab indices stay valid while the bar is drawn.

use super::Tabs;
use super::bar::BarAction;
use crate::commands::{Cmd, Command};
use egui::Ui;
use filemar_core::folder_colors::{PALETTE, Rgb};
use filemar_core::i18n::t;

pub enum TabCmd {
    Activate(usize),
    Close(usize),
    CloseOthers(usize),
    CloseRight(usize),
    Duplicate(usize),
    /// Pin (`true`) or unpin tab `usize`.
    Pin(usize, bool),
    Refresh(usize),
    /// New tab at the end, showing the active tab's folder; the address bar gets the focus.
    NewTab,
    ReopenClosed,
    MoveToNewWindow(usize),
    /// Move tab `0` to the window with session id `1` (of this or another process).
    MoveToWindow(usize, String),
    AddToNewGroup(usize),
    AddToGroup(usize, String),
    RemoveFromGroup(usize),
    ToggleGroup(String),
    StartRename(String),
    Rename(String, String),
    Recolor(String, Rgb),
    NewTabInGroup(String),
    Ungroup(String),
    CloseGroup(String),
    MoveGroupToNewWindow(String),
    /// Move group `0` to the window with session id `1`.
    MoveGroupToWindow(String, String),
    /// Move group `String` before the previous group (`true`) or after the next one (settings page).
    ReorderGroup(String, bool),
    /// Move group `String` past its right (`true`) or left neighbor.
    MoveGroup(String, bool),
    /// Folder color of tab `usize`'s folder (`None` removes it).
    FolderColor(usize, Option<Rgb>),
}

/// Applies `cmd`; what needs the window or the runner goes to `out`.
pub fn apply(tabs: &mut Tabs, cmd: TabCmd, out: &mut Vec<BarAction>) {
    match cmd {
        TabCmd::Activate(i) => tabs.activate(i),
        TabCmd::Close(i) => {
            if !tabs.close(i) {
                out.push(BarAction::CloseWindow);
            }
        }
        TabCmd::CloseOthers(i) => {
            let keep = tabs.tabs.get(i).map(|t| t.id);
            // Like the browsers: pinned tabs stay.
            let ids: Vec<u64> =
                tabs.tabs.iter().filter(|t| !t.pinned).map(|t| t.id).filter(|id| Some(*id) != keep).collect();
            close_or_ask(tabs, ids, out);
        }
        TabCmd::CloseRight(i) => {
            let ids: Vec<u64> = tabs.tabs.iter().skip(i + 1).filter(|t| !t.pinned).map(|t| t.id).collect();
            close_or_ask(tabs, ids, out);
        }
        TabCmd::Duplicate(i) => {
            let Some(tab) = tabs.tabs.get(i) else { return };
            let (path, history, group) = (tab.path.clone(), tab.history.clone(), tab.group.clone());
            let at = tabs.open(path, Some(i + 1), group, true);
            tabs.tabs[at].history = history;
        }
        TabCmd::Pin(i, pinned) => tabs.set_pinned(i, pinned),
        TabCmd::Refresh(i) => {
            if let Some(list) = tabs.tabs.get_mut(i).and_then(|t| t.list.as_mut()) {
                list.refresh();
            }
        }
        TabCmd::NewTab => {
            let path = tabs.active_tab().path.clone();
            let end = tabs.tabs.len();
            tabs.open(path, Some(end), None, true);
            out.push(BarAction::FocusAddress);
        }
        TabCmd::ReopenClosed => tabs.reopen_closed(),
        TabCmd::MoveToNewWindow(i) => {
            if tabs.tabs.len() > 1
                && let Some(tab) = tabs.tabs.get(i)
            {
                out.push(BarAction::MoveToNewWindow { ids: vec![tab.id] });
            }
        }
        TabCmd::MoveToWindow(i, window) => {
            if let Some(tab) = tabs.tabs.get(i) {
                out.push(BarAction::MoveToWindow { ids: vec![tab.id], window });
            }
        }
        TabCmd::AddToNewGroup(i) => {
            if let Some(group) = tabs.add_to_new_group(i) {
                out.push(BarAction::NameGroup { group, new: true });
            }
        }
        TabCmd::AddToGroup(i, g) => tabs.add_to_group(i, &g),
        TabCmd::RemoveFromGroup(i) => tabs.remove_from_group(i),
        TabCmd::ToggleGroup(g) => tabs.toggle_collapsed(&g),
        TabCmd::StartRename(g) => out.push(BarAction::NameGroup { group: g, new: false }),
        TabCmd::MoveGroup(g, right) => tabs.move_group(&g, right),
        TabCmd::FolderColor(i, color) => {
            if let Some(tab) = tabs.tabs.get(i) {
                out.push(BarAction::FolderColor { path: tab.path.clone(), color });
            }
        }
        TabCmd::Rename(g, name) => tabs.rename_group(&g, &name),
        TabCmd::Recolor(g, color) => tabs.recolor_group(&g, color),
        TabCmd::NewTabInGroup(g) => {
            let path = tabs.active_tab().path.clone();
            tabs.new_tab_in_group(&g, path);
            out.push(BarAction::FocusAddress);
        }
        TabCmd::Ungroup(g) => tabs.ungroup(&g),
        TabCmd::CloseGroup(g) => {
            let ids = tabs.group_tab_ids(&g);
            close_or_ask(tabs, ids, out);
        }
        TabCmd::MoveGroupToNewWindow(g) => {
            let ids = tabs.group_tab_ids(&g);
            if ids.len() < tabs.tabs.len() {
                out.push(BarAction::MoveToNewWindow { ids });
            }
        }
        TabCmd::MoveGroupToWindow(g, window) => {
            let ids = tabs.group_tab_ids(&g);
            if !ids.is_empty() {
                out.push(BarAction::MoveToWindow { ids, window });
            }
        }
        TabCmd::ReorderGroup(g, up) => tabs.reorder_group(&g, up),
    }
}

/// Closing this many tabs at once asks first (when the setting is on), like FileMan.
pub const CONFIRM_CLOSE_FROM: usize = 3;

/// Closes the tabs `ids` – or asks first when they are many and the user wants to be asked.
fn close_or_ask(tabs: &mut Tabs, ids: Vec<u64>, out: &mut Vec<BarAction>) {
    if tabs.confirm_close && ids.len() >= CONFIRM_CLOSE_FROM {
        out.push(BarAction::ConfirmClose(ids));
    } else {
        close_now(tabs, &ids, out);
    }
}

/// Closes the tabs `ids`; closing every tab closes the window.
pub fn close_now(tabs: &mut Tabs, ids: &[u64], out: &mut Vec<BarAction>) {
    if !ids.is_empty() && ids.len() >= tabs.tabs.len() {
        out.push(BarAction::CloseWindow);
    } else {
        tabs.close_many(ids);
    }
}

fn item(ui: &mut Ui, cmds: &mut Vec<TabCmd>, label: &'static str, shortcut: Option<Cmd>, enabled: bool, cmd: TabCmd) {
    let mut button = egui::Button::new(t(label));
    if let Some(s) = shortcut.and_then(|c| Command::get(c).shortcut_label()) {
        button = button.shortcut_text(s);
    }
    if ui.add_enabled(enabled, button).clicked() {
        cmds.push(cmd);
        ui.close();
    }
}

/// Context menu of tab `i`.
pub fn tab_menu(ui: &mut Ui, tabs: &Tabs, i: usize, windows: Windows, cmds: &mut Vec<TabCmd>) {
    let n = tabs.tabs.len();
    item(ui, cmds, "New tab", Some(Cmd::NewTab), true, TabCmd::NewTab);
    item(ui, cmds, "Duplicate tab", None, true, TabCmd::Duplicate(i));
    item(ui, cmds, "Refresh", Some(Cmd::Refresh), true, TabCmd::Refresh(i));
    let pinned = tabs.tabs[i].pinned;
    let label = if pinned { "Unpin tab" } else { "Pin tab" };
    item(ui, cmds, label, Some(Cmd::PinTab), true, TabCmd::Pin(i, !pinned));
    folder_color_menu(ui, i, cmds);
    ui.separator();
    item(ui, cmds, "Add tab to new group", None, true, TabCmd::AddToNewGroup(i));
    let own = tabs.tabs[i].group.clone();
    let others: Vec<(String, String, Rgb)> = tabs
        .groups
        .iter()
        .filter(|g| Some(&g.id) != own.as_ref())
        .map(|g| (g.id.clone(), group_label(&g.name), g.color))
        .collect();
    if !others.is_empty() {
        ui.menu_button(t("Add tab to group"), |ui| {
            for (id, label, color) in others {
                if ui.button(egui::RichText::new(format!("●  {label}")).color(rgb(color))).clicked() {
                    cmds.push(TabCmd::AddToGroup(i, id));
                    ui.close();
                }
            }
        });
    }
    if own.is_some() {
        item(ui, cmds, "Remove from group", None, true, TabCmd::RemoveFromGroup(i));
    }
    ui.separator();
    if windows.others().next().is_some() {
        ui.menu_button(t("Move tab to window"), |ui| {
            item(ui, cmds, "New window", None, n > 1, TabCmd::MoveToNewWindow(i));
            other_windows(ui, windows, cmds, |window| TabCmd::MoveToWindow(i, window));
        });
    } else {
        item(ui, cmds, "Move tab to new window", None, n > 1, TabCmd::MoveToNewWindow(i));
    }
    ui.separator();
    item(ui, cmds, "Close tab", Some(Cmd::CloseTab), true, TabCmd::Close(i));
    item(ui, cmds, "Close other tabs", None, n > 1, TabCmd::CloseOthers(i));
    item(ui, cmds, "Close tabs to the right", None, i + 1 < n, TabCmd::CloseRight(i));
    item(ui, cmds, "Reopen closed tab", Some(Cmd::ReopenClosedTab), tabs.can_reopen(), TabCmd::ReopenClosed);
}

/// The open windows (a group menu offers the others), the session id of this one and the windows of other
/// filemar processes.
#[derive(Clone, Copy)]
pub struct Windows<'a> {
    pub all: &'a [crate::app::WindowInfo],
    pub own: &'a str,
    pub peers: &'a [crate::runner::PeerWindow],
}

impl<'a> Windows<'a> {
    /// The other windows as menu items: "Window n" with the active tab's title, this process' windows first.
    fn others(self) -> impl Iterator<Item = (String, &'a str, &'a str)> {
        let own = self.all.iter().enumerate().filter(move |(_, w)| w.id != self.own);
        let own = own.map(|(n, w)| (n + 1, w.id.as_str(), w.title.as_str()));
        let base = self.all.len();
        let peers = self.peers.iter().enumerate().map(move |(n, w)| (base + n + 1, w.id.as_str(), w.title.as_str()));
        own.chain(peers).map(|(n, id, title)| (filemar_core::tf!("Window {}", n), id, title))
    }
}

/// The other windows as items of a "Move … to window" menu, after a separator.
fn other_windows(ui: &mut Ui, windows: Windows, cmds: &mut Vec<TabCmd>, cmd: impl Fn(String) -> TabCmd) {
    let mut first = true;
    for (label, id, title) in windows.others() {
        if std::mem::take(&mut first) {
            ui.separator();
        }
        if ui.add(egui::Button::new(label).shortcut_text(title)).clicked() {
            cmds.push(cmd(id.to_owned()));
            ui.close();
        }
    }
}

/// Context menu of the chip of group `id`.
pub fn group_menu(ui: &mut Ui, tabs: &Tabs, id: &str, windows: Windows, cmds: &mut Vec<TabCmd>) {
    let Some(group) = tabs.group(id) else { return };
    let members = tabs.group_span(id).len();
    let gid = || id.to_owned();
    item(ui, cmds, "Rename group …", None, true, TabCmd::StartRename(gid()));
    ui.menu_button(t("Color"), |ui| {
        for (name, color) in PALETTE {
            let mark = if group.color == color { "✓ " } else { "   " };
            if ui.button(egui::RichText::new(format!("{mark}●  {}", t(name))).color(rgb(color))).clicked() {
                cmds.push(TabCmd::Recolor(gid(), color));
                ui.close();
            }
        }
    });
    let label = if group.collapsed { "Expand group" } else { "Collapse group" };
    item(ui, cmds, label, None, true, TabCmd::ToggleGroup(gid()));
    ui.separator();
    let span = tabs.group_span(id);
    item(ui, cmds, "Move group left", None, span.start > tabs.pinned_count(), TabCmd::MoveGroup(gid(), false));
    item(ui, cmds, "Move group right", None, span.end < tabs.tabs.len(), TabCmd::MoveGroup(gid(), true));
    ui.separator();
    item(ui, cmds, "New tab in group", None, true, TabCmd::NewTabInGroup(gid()));
    move_to_window_menu(ui, members < tabs.tabs.len(), windows, cmds, id);
    ui.separator();
    item(ui, cmds, "Ungroup", None, true, TabCmd::Ungroup(gid()));
    item(ui, cmds, "Close group", None, true, TabCmd::CloseGroup(gid()));
}

/// "Move group to window": a new window (not when the group holds every tab) and the other windows.
fn move_to_window_menu(ui: &mut Ui, can_new: bool, windows: Windows, cmds: &mut Vec<TabCmd>, id: &str) {
    ui.menu_button(t("Move group to window"), |ui| {
        item(ui, cmds, "New window", None, can_new, TabCmd::MoveGroupToNewWindow(id.to_owned()));
        other_windows(ui, windows, cmds, |window| TabCmd::MoveGroupToWindow(id.to_owned(), window));
    });
}

/// "Folder color" of a tab: colors the tab (and its folder everywhere), like the list's "Folder color".
fn folder_color_menu(ui: &mut Ui, i: usize, cmds: &mut Vec<TabCmd>) {
    ui.menu_button(t("Folder color"), |ui| {
        for (name, color) in PALETTE {
            if ui.button(egui::RichText::new(format!("●  {}", t(name))).color(rgb(color))).clicked() {
                cmds.push(TabCmd::FolderColor(i, Some(color)));
                ui.close();
            }
        }
        ui.separator();
        if ui.button(t("No color")).clicked() {
            cmds.push(TabCmd::FolderColor(i, None));
            ui.close();
        }
    });
}

/// "Work", or "Unnamed group" for a group without a name.
pub fn group_label(name: &str) -> String {
    if name.is_empty() { t("Unnamed group").to_owned() } else { name.to_owned() }
}

pub fn rgb(c: Rgb) -> egui::Color32 {
    egui::Color32::from_rgb(c.0, c.1, c.2)
}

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
            tabs.close_many(&ids);
        }
        TabCmd::CloseRight(i) => {
            let ids: Vec<u64> = tabs.tabs.iter().skip(i + 1).filter(|t| !t.pinned).map(|t| t.id).collect();
            tabs.close_many(&ids);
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
                out.push(BarAction::MoveToNewWindow { ids: vec![tab.id], keep_group: false });
            }
        }
        TabCmd::AddToNewGroup(i) => {
            tabs.add_to_new_group(i);
        }
        TabCmd::AddToGroup(i, g) => tabs.add_to_group(i, &g),
        TabCmd::RemoveFromGroup(i) => tabs.remove_from_group(i),
        TabCmd::ToggleGroup(g) => tabs.toggle_collapsed(&g),
        TabCmd::StartRename(g) => {
            let name = tabs.group(&g).map(|x| x.name.clone()).unwrap_or_default();
            tabs.bar.renaming = Some(super::bar::Renaming { group: g, text: name, focused: false });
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
            if !tabs.close_group(&g) {
                out.push(BarAction::CloseWindow);
            }
        }
        TabCmd::MoveGroupToNewWindow(g) => {
            let ids = tabs.group_tab_ids(&g);
            if ids.len() < tabs.tabs.len() {
                out.push(BarAction::MoveToNewWindow { ids, keep_group: true });
            }
        }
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
pub fn tab_menu(ui: &mut Ui, tabs: &Tabs, i: usize, cmds: &mut Vec<TabCmd>) {
    let n = tabs.tabs.len();
    item(ui, cmds, "New tab", Some(Cmd::NewTab), true, TabCmd::NewTab);
    item(ui, cmds, "Duplicate tab", None, true, TabCmd::Duplicate(i));
    item(ui, cmds, "Refresh", Some(Cmd::Refresh), true, TabCmd::Refresh(i));
    let pinned = tabs.tabs[i].pinned;
    let label = if pinned { "Unpin tab" } else { "Pin tab" };
    item(ui, cmds, label, Some(Cmd::PinTab), true, TabCmd::Pin(i, !pinned));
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
    item(ui, cmds, "Move tab to new window", None, n > 1, TabCmd::MoveToNewWindow(i));
    ui.separator();
    item(ui, cmds, "Close tab", Some(Cmd::CloseTab), true, TabCmd::Close(i));
    item(ui, cmds, "Close other tabs", None, n > 1, TabCmd::CloseOthers(i));
    item(ui, cmds, "Close tabs to the right", None, i + 1 < n, TabCmd::CloseRight(i));
    item(ui, cmds, "Reopen closed tab", Some(Cmd::ReopenClosedTab), tabs.can_reopen(), TabCmd::ReopenClosed);
}

/// Context menu of the chip of group `id`.
pub fn group_menu(ui: &mut Ui, tabs: &Tabs, id: &str, cmds: &mut Vec<TabCmd>) {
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
    item(ui, cmds, "New tab in group", None, true, TabCmd::NewTabInGroup(gid()));
    let movable = members < tabs.tabs.len();
    item(ui, cmds, "Move group to new window", None, movable, TabCmd::MoveGroupToNewWindow(gid()));
    ui.separator();
    item(ui, cmds, "Ungroup", None, true, TabCmd::Ungroup(gid()));
    item(ui, cmds, "Close group", None, true, TabCmd::CloseGroup(gid()));
}

/// "Work", or "Unnamed group" for a group without a name.
pub fn group_label(name: &str) -> String {
    if name.is_empty() { t("Unnamed group").to_owned() } else { name.to_owned() }
}

pub fn rgb(c: Rgb) -> egui::Color32 {
    egui::Color32::from_rgb(c.0, c.1, c.2)
}

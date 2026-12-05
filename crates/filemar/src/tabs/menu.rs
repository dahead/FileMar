//! Tab and group commands ([`TabCmd`]) – from the context menus of tabs and group chips, the tab bar and the
//! keyboard – and the context menus themselves. What needs the window (closing it, other windows, dialogs) comes
//! back as a [`BarAction`].

use super::GroupTarget;
use super::tab::PinState;
use super::{GroupName, Half, Tabs};
use crate::commands::Cmd;
use crate::dialogs::DialogMode;
use crate::widgets::menu::MenuEntry;
use crate::window_ref::WindowRef;
use filemar_core::folder_colors::{PaletteColor, Rgb};
use filemar_core::session::GroupId;
use filemar_core::step::Step;
use filemar_fs::path::Place;
use filemar_i18n::t;
use filemar_i18n::tr_mark;
use filemar_ui_base::color::RgbExt as _;
use gpui::{App, Point, Window};
use std::rc::Rc;

pub(crate) use super::tab::TabId;

#[derive(Clone, Debug)]
pub(crate) enum TabCmd {
    Activate(TabId),
    Close(TabId),
    CloseOthers(TabId),
    CloseRight(TabId),
    Duplicate(TabId),
    /// Pin or unpin tab `TabId`.
    Pin(TabId, PinState),
    Refresh(TabId),
    /// New tab showing the active tab's folder in the default view; the address bar gets the focus.
    NewTab,
    ReopenClosed,
    MoveToNewWindow(TabId),
    /// Move tab `0` to the window with session id `1`.
    MoveToWindow(TabId, WindowRef),
    AddToNewGroup(TabId),
    AddToGroup(TabId, GroupId),
    RemoveFromGroup(TabId),
    ToggleGroup(GroupId),
    StartRename(GroupId),
    Rename(GroupId, Option<GroupName>),
    Recolor(GroupId, Rgb),
    NewTabInGroup(GroupId),
    Ungroup(GroupId),
    CloseGroup(GroupId),
    MoveGroupToNewWindow(GroupId),
    /// Move group `0` to the window with session id `1`.
    MoveGroupToWindow(GroupId, WindowRef),
    /// Move group `GroupId` before the previous group or after the next one (settings page).
    ReorderGroup(GroupId, Step),
    /// A new group without tabs at the end of the bar.
    NewGroup,
    /// Move group `GroupId` past its right (next) or left (previous) neighbor.
    MoveGroup(GroupId, Step),
    /// Split tab `TabId`: a new half in its folder opens right of it.
    Split(TabId),
    /// Pair tab `0` with tab `1` (it moves right of tab `0`).
    SplitWith(TabId, TabId),
    /// End the split view of tab `TabId` (both tabs stay).
    Separate(TabId),
    /// Folder color of tab `TabId`'s folder (`None` removes it).
    FolderColor(TabId, Option<Rgb>),
    /// Open these folders as new tabs in the background in a group (folder context menus).
    OpenInGroup(Vec<Place>, GroupTarget),
}

/// What the tab bar asks of its window.
#[derive(Debug)]
pub(crate) enum BarAction {
    /// The last tab was closed.
    CloseWindow,
    /// A new tab was opened with Ctrl+T or "+": the address bar takes the focus.
    FocusAddress,
    /// Reload the list of the tab with this id.
    Refresh(TabId),
    /// Tabs moving to a new window; groups all of whose tabs move go along with their name and color.
    MoveToNewWindow { ids: Vec<TabId> },
    /// Tabs (a group) moving to the window with this session id.
    MoveToWindow { ids: Vec<TabId>, window: WindowRef },
    /// Closing these tabs (and the group closed with them) needs the user's confirmation first.
    ConfirmClose(Vec<TabId>, Option<GroupId>),
    /// Tabs dragged out of the bar and released at `pointer` (window coordinates).
    Detach { ids: Vec<TabId>, pointer: Point<f32> },
    /// Ask for a group's name and color (new: it was just created).
    NameGroup { group: GroupId, mode: DialogMode },
    /// Folder color of a tab's folder (the tab shows it).
    FolderColor { path: std::path::PathBuf, color: Option<Rgb> },
    /// Every tab was dragged out: the window joins the one under the pointer.
    MergeWindow(Point<f32>),
}

/// Applies `cmd`; what needs the window or other windows goes to `out`. A command for a tab that is gone does
/// nothing.
pub(crate) fn apply(tabs: &mut Tabs, cmd: TabCmd, out: &mut Vec<BarAction>) {
    let at = |tabs: &Tabs, id: TabId| tabs.strip().position_of(id);
    match cmd {
        TabCmd::Activate(id) => {
            if let Some(i) = at(tabs, id) {
                tabs.strip_mut().activate(i);
            }
        }
        TabCmd::Close(id) => {
            if let Some(i) = at(tabs, id)
                && !tabs.close(i)
            {
                out.push(BarAction::CloseWindow);
            }
        }
        TabCmd::CloseOthers(id) => {
            // Like the browsers: pinned tabs stay.
            let ids: Vec<TabId> =
                tabs.strip().tabs().iter().filter(|t| !t.pinned() && t.id() != id).map(|t| t.id()).collect();
            close_or_ask(tabs, ids, None, out);
        }
        TabCmd::CloseRight(id) => {
            let Some(i) = at(tabs, id) else { return };
            let ids: Vec<TabId> =
                tabs.strip().tabs().iter().skip(i + 1).filter(|t| !t.pinned()).map(|t| t.id()).collect();
            close_or_ask(tabs, ids, None, out);
        }
        TabCmd::Duplicate(id) => {
            let Some(i) = at(tabs, id) else { return };
            let tab = &tabs.strip().tabs()[i];
            let (place, history, group) = (tab.place().clone(), tab.history().clone(), tab.group().cloned());
            let look = tab.saved().look.clone();
            let new = tabs.open(place, Some(i + 1), group, true);
            *tabs.strip_mut().tab_mut(new).history_mut() = history;
            tabs.strip_mut().tab_mut(new).saved_mut().look = look;
        }
        TabCmd::Pin(id, pin) => {
            if let Some(i) = at(tabs, id) {
                tabs.set_pin(i, pin);
            }
        }
        TabCmd::Refresh(id) => {
            if at(tabs, id).is_some() {
                out.push(BarAction::Refresh(id));
            }
        }
        TabCmd::NewTab => {
            // Where the setting says; next to the current tab it joins the current tab's group.
            let active = tabs.strip().active_tab();
            let (place, group) = (active.place().clone(), active.group().cloned());
            tabs.open(place, None, group, true);
            out.push(BarAction::FocusAddress);
        }
        TabCmd::ReopenClosed => tabs.reopen_closed(),
        TabCmd::MoveToNewWindow(id) => {
            if tabs.strip().tabs().len() > 1 && at(tabs, id).is_some() {
                out.push(BarAction::MoveToNewWindow { ids: vec![id] });
            }
        }
        TabCmd::MoveToWindow(id, window) => {
            if at(tabs, id).is_some() {
                out.push(BarAction::MoveToWindow { ids: vec![id], window });
            }
        }
        TabCmd::AddToNewGroup(id) => {
            if let Some(group) = at(tabs, id).and_then(|i| tabs.grouping().add_to_new_group(i)) {
                out.push(BarAction::NameGroup { group, mode: DialogMode::New });
            }
        }
        TabCmd::AddToGroup(id, g) => {
            if let Some(i) = at(tabs, id) {
                tabs.grouping().add_to_group(i, &g);
            }
        }
        TabCmd::RemoveFromGroup(id) => {
            if let Some(i) = at(tabs, id) {
                tabs.grouping().remove_from_group(i);
            }
        }
        TabCmd::Split(id) => {
            if let Some(i) = at(tabs, id) {
                let place = tabs.strip().tabs()[i].place().clone();
                tabs.split(i, place);
            }
        }
        TabCmd::SplitWith(id, other) => {
            if let (Some(a), Some(b)) = (at(tabs, id), at(tabs, other)) {
                tabs.pair_with(a, b, Half::Right);
            }
        }
        TabCmd::Separate(id) => {
            if let Some(i) = at(tabs, id) {
                tabs.separate(i);
            }
        }
        TabCmd::ToggleGroup(g) => tabs.grouping().toggle_collapsed(&g),
        TabCmd::StartRename(g) => out.push(BarAction::NameGroup { group: g, mode: DialogMode::Edit }),
        TabCmd::MoveGroup(g, step) => tabs.grouping().move_group(&g, step),
        TabCmd::FolderColor(id, color) => {
            if let Some(i) = at(tabs, id) {
                out.push(BarAction::FolderColor { path: tabs.strip().tabs()[i].place().to_path(), color });
            }
        }
        TabCmd::Rename(g, name) => {
            tabs.strip_mut().groups_mut().rename(&g, name);
        }
        TabCmd::Recolor(g, color) => {
            tabs.strip_mut().groups_mut().recolor(&g, color);
        }
        TabCmd::NewTabInGroup(g) => {
            let place = tabs.strip().active_tab().place().clone();
            tabs.grouping().new_tab_in_group(&g, place);
            out.push(BarAction::FocusAddress);
        }
        TabCmd::Ungroup(g) => tabs.grouping().ungroup(&g),
        TabCmd::CloseGroup(g) => {
            let ids = tabs.strip().group_tab_ids(&g);
            close_or_ask(tabs, ids, Some(g), out);
        }
        TabCmd::MoveGroupToNewWindow(g) => {
            let ids = tabs.strip().group_tab_ids(&g);
            if ids.len() < tabs.strip().tabs().len() {
                out.push(BarAction::MoveToNewWindow { ids });
            }
        }
        TabCmd::MoveGroupToWindow(g, window) => {
            let ids = tabs.strip().group_tab_ids(&g);
            if !ids.is_empty() {
                out.push(BarAction::MoveToWindow { ids, window });
            }
        }
        TabCmd::ReorderGroup(g, step) => tabs.grouping().reorder_group(&g, step),
        TabCmd::NewGroup => {
            tabs.grouping().new_empty_group();
        }
        TabCmd::OpenInGroup(paths, target) => {
            if let Some(group) = tabs.grouping().open_in_group(&paths, &target)
                && let GroupTarget::New = target
            {
                out.push(BarAction::NameGroup { group, mode: DialogMode::New });
            }
        }
    }
}

/// Closing this many tabs at once asks first (when the setting is on).
pub(crate) const CONFIRM_CLOSE_FROM: usize = 3;

/// Closes the tabs `ids` – or asks first when they are many and the user wants to be asked.
/// Closes the tabs `ids` and ends `group` with them – or asks first when they are many and the user wants to be
/// asked.
fn close_or_ask(tabs: &mut Tabs, ids: Vec<TabId>, group: Option<GroupId>, out: &mut Vec<BarAction>) {
    if tabs.confirm_close() && ids.len() >= CONFIRM_CLOSE_FROM {
        out.push(BarAction::ConfirmClose(ids, group));
    } else {
        close_now(tabs, &ids, group.as_ref(), out);
    }
}

/// Closes the tabs `ids` and ends `group` (its tabs that stayed open – a file with unsaved changes – leave it);
/// closing every tab closes the window.
pub(crate) fn close_now(tabs: &mut Tabs, ids: &[TabId], group: Option<&GroupId>, out: &mut Vec<BarAction>) {
    if !ids.is_empty() && ids.len() >= tabs.strip().tabs().len() {
        out.push(BarAction::CloseWindow);
    } else {
        tabs.close_many(ids);
        if let Some(group) = group {
            tabs.grouping().ungroup(group);
        }
    }
}

/// Sends a tab command to the window the menu belongs to.
pub(crate) type Send = Rc<dyn Fn(TabCmd, &mut Window, &mut App)>;

pub(crate) use crate::window_list::OtherWindows;

fn item(send: &Send, label: &'static str, shortcut: Option<Cmd>, enabled: bool, cmd: TabCmd, cx: &App) -> MenuEntry {
    item_with(send, label, shortcut.and_then(|c| crate::commands::keymap::shortcut_label(c, cx)), enabled, cmd)
}

fn item_with(send: &Send, label: &'static str, keys: Option<String>, enabled: bool, cmd: TabCmd) -> MenuEntry {
    let send = send.clone();
    MenuEntry::item(t(label), move |window, cx| send(cmd.clone(), window, cx)).shortcut(keys).enabled(enabled)
}

/// Context menu of tab `i`.
pub(crate) fn tab_menu(tabs: &Tabs, i: usize, others: &OtherWindows, send: &Send, cx: &App) -> Vec<MenuEntry> {
    let n = tabs.strip().tabs().len();
    let (id, pin) = (tabs.strip().tabs()[i].id(), tabs.strip().tabs()[i].pin());
    let mut entries = vec![
        item(send, tr_mark!("common.new_tab"), Some(Cmd::NewTab), true, TabCmd::NewTab, cx),
        item(send, tr_mark!("common.duplicate_tab"), None, true, TabCmd::Duplicate(id), cx),
        item(send, tr_mark!("common.refresh"), Some(Cmd::Refresh), true, TabCmd::Refresh(id), cx),
        item(
            send,
            match pin {
                PinState::Pinned => tr_mark!("tabs.unpin_tab"),
                PinState::Unpinned => tr_mark!("common.pin_tab"),
            },
            Some(Cmd::PinTab),
            true,
            TabCmd::Pin(id, pin.toggled()),
            cx,
        ),
        folder_color_menu(id, send, cx),
        MenuEntry::Separator,
    ];
    split_entries(&mut entries, tabs, i, send, cx);
    entries.push(MenuEntry::Separator);
    entries.push(item(send, tr_mark!("common.add_tab_new_group"), None, true, TabCmd::AddToNewGroup(id), cx));
    let own = tabs.strip().tabs()[i].group().cloned();
    let others_groups: Vec<MenuEntry> = (tabs.strip().groups().all().iter())
        .filter(|g| Some(&g.id) != own.as_ref())
        .map(|g| {
            let send = send.clone();
            let gid = g.id;
            MenuEntry::item(group_label(g.name.as_ref()), move |window, cx| {
                send(TabCmd::AddToGroup(id, gid), window, cx)
            })
            .dot(g.color.to_rgba())
        })
        .collect();
    if !others_groups.is_empty() {
        entries.push(MenuEntry::submenu(t("tabs.add_tab_group"), others_groups));
    }
    if let Some(group) = own {
        entries.push(item(send, tr_mark!("common.rename_group"), None, true, TabCmd::StartRename(group), cx));
        entries.push(item(send, tr_mark!("tabs.remove_group"), None, true, TabCmd::RemoveFromGroup(id), cx));
    }
    entries.push(MenuEntry::Separator);
    if others.is_empty() {
        entries.push(item(send, tr_mark!("common.move_tab_new_window"), None, n > 1, TabCmd::MoveToNewWindow(id), cx));
    } else {
        let mut sub = vec![item(send, tr_mark!("common.new_window"), None, n > 1, TabCmd::MoveToNewWindow(id), cx)];
        other_windows(&mut sub, others, send, move |w| TabCmd::MoveToWindow(id, w));
        entries.push(MenuEntry::submenu(t("tabs.move_tab_window"), sub));
    }
    entries.extend([
        MenuEntry::Separator,
        item(send, tr_mark!("common.close_tab"), Some(Cmd::CloseTab), true, TabCmd::Close(id), cx),
        item(send, tr_mark!("common.close_other_tabs"), None, n > 1, TabCmd::CloseOthers(id), cx),
        item(send, tr_mark!("common.close_tabs_right"), None, i + 1 < n, TabCmd::CloseRight(id), cx),
        item(
            send,
            tr_mark!("common.reopen_closed_tab"),
            Some(Cmd::ReopenClosedTab),
            tabs.can_reopen(),
            TabCmd::ReopenClosed,
            cx,
        ),
    ]);
    entries
}

/// The split view entries of tab `i`'s menu: "Separate split view" for a half; else "Split view" (a new half in its
/// folder) and "Split with tab ▸" listing the other tabs (only when there are any).
fn split_entries(entries: &mut Vec<MenuEntry>, tabs: &Tabs, i: usize, send: &Send, cx: &App) {
    let id = tabs.strip().tabs()[i].id();
    if tabs.splits().partner(tabs.strip().tabs(), i).is_some() {
        entries.push(item(send, tr_mark!("tabs.separate_split"), Some(Cmd::SplitView), true, TabCmd::Separate(id), cx));
        return;
    }
    entries.push(item(send, tr_mark!("cmd.split_view"), Some(Cmd::SplitView), true, TabCmd::Split(id), cx));
    let others: Vec<MenuEntry> = (tabs.strip().tabs().iter().enumerate())
        .filter(|&(j, _)| j != i)
        .map(|(_, tab)| {
            let (send, other) = (send.clone(), tab.id());
            let label = tab.folder_title(cx).into_owned();
            MenuEntry::item(label, move |window, cx| send(TabCmd::SplitWith(id, other), window, cx))
        })
        .collect();
    if !others.is_empty() {
        entries.push(MenuEntry::submenu(t("tabs.split_with_tab"), others));
    }
}

/// The other windows as items of a "Move … to window" menu, after a separator.
fn other_windows(entries: &mut Vec<MenuEntry>, others: &OtherWindows, send: &Send, cmd: impl Fn(WindowRef) -> TabCmd) {
    if !others.is_empty() {
        entries.push(MenuEntry::Separator);
    }
    for (label, id, title) in others {
        let send = send.clone();
        let cmd = cmd(id.clone());
        let entry = MenuEntry::item(label.clone(), move |window, cx| send(cmd.clone(), window, cx));
        entries.push(entry.shortcut(Some(title.clone())));
    }
}

/// Context menu of the chip of group `id`.
pub(crate) fn group_menu(tabs: &Tabs, id: &GroupId, others: &OtherWindows, send: &Send, cx: &App) -> Vec<MenuEntry> {
    let Some(group) = tabs.strip().groups().get(id) else { return Vec::new() };
    let members = tabs.strip().group_span(id).len();
    let gid = || id.to_owned();
    let colors = PaletteColor::ALL
        .into_iter()
        .map(|color| {
            let (send, gid, name, color) = (send.clone(), gid(), color.message_id(), color.rgb());
            MenuEntry::item(t(name), move |window, cx| send(TabCmd::Recolor(gid, color), window, cx))
                .dot(color.to_rgba())
                .checked(group.color == color)
        })
        .collect();
    // Only a group with tabs has a chip, so this menu always has tabs to fold, move and close.
    let span = tabs.strip().group_span(id);
    let collapse = if group.collapsed { tr_mark!("tabs.expand_group") } else { tr_mark!("tabs.collapse_group") };
    let mut move_to = vec![item(
        send,
        tr_mark!("common.new_window"),
        None,
        members < tabs.strip().tabs().len(),
        TabCmd::MoveGroupToNewWindow(gid()),
        cx,
    )];
    other_windows(&mut move_to, others, send, |w| TabCmd::MoveGroupToWindow(gid(), w));
    let (start, end) = (span.start, span.end);
    vec![
        item(send, tr_mark!("common.rename_group"), None, true, TabCmd::StartRename(gid()), cx),
        MenuEntry::submenu(t("tabs.color"), colors),
        item(send, collapse, None, true, TabCmd::ToggleGroup(gid()), cx),
        MenuEntry::Separator,
        item(
            send,
            tr_mark!("tabs.move_group_left"),
            None,
            start > tabs.strip().pinned_count(),
            TabCmd::MoveGroup(gid(), Step::Previous),
            cx,
        ),
        item(
            send,
            tr_mark!("tabs.move_group_right"),
            None,
            end < tabs.strip().tabs().len(),
            TabCmd::MoveGroup(gid(), Step::Next),
            cx,
        ),
        MenuEntry::Separator,
        item(send, tr_mark!("tabs.new_tab_group"), None, true, TabCmd::NewTabInGroup(gid()), cx),
        MenuEntry::submenu(t("tabs.move_group_window"), move_to),
        MenuEntry::Separator,
        item(send, tr_mark!("common.ungroup"), None, true, TabCmd::Ungroup(gid()), cx),
        item(send, tr_mark!("common.close_group"), None, true, TabCmd::CloseGroup(gid()), cx),
    ]
}

/// "Folder color" of a tab: colors the tab (and its folder everywhere), like the list's "Folder color".
fn folder_color_menu(id: TabId, send: &Send, cx: &App) -> MenuEntry {
    let mut entries: Vec<MenuEntry> = PaletteColor::ALL
        .into_iter()
        .map(|color| {
            let (send, name, color) = (send.clone(), color.message_id(), color.rgb());
            MenuEntry::item(t(name), move |window, cx| send(TabCmd::FolderColor(id, Some(color)), window, cx))
                .dot(color.to_rgba())
        })
        .collect();
    entries.push(MenuEntry::Separator);
    entries.push(item(send, tr_mark!("common.no_color"), None, true, TabCmd::FolderColor(id, None), cx));
    MenuEntry::submenu(t("common.folder_color"), entries)
}

/// "Tabs ▸" of a folder's context menu: `entries` (the menu's own "Open in new tab", "Open in new tab group"), then
/// "Open in tab group ▸" with every group of the window, in bar order, that opens `paths` in it.
pub(crate) fn folder_tabs_menu(
    tabs: &Tabs,
    paths: &[std::path::PathBuf],
    mut entries: Vec<MenuEntry>,
    send: &Send,
) -> MenuEntry {
    // The folders come as paths from the list: their places are read here, once.
    let places: Vec<Place> = paths.iter().filter_map(|p| crate::archive::place_of(p)).collect();
    let groups: Vec<MenuEntry> = (tabs.places().group_order().iter().filter_map(|id| tabs.strip().groups().get(id)))
        .map(|g| {
            let cmd = TabCmd::OpenInGroup(places.clone(), GroupTarget::Existing(g.id));
            let send = send.clone();
            MenuEntry::item(group_label(g.name.as_ref()), move |window, cx| send(cmd.clone(), window, cx))
                .dot(g.color.to_rgba())
                .enabled(!paths.is_empty())
        })
        .collect();
    if !groups.is_empty() {
        entries.push(MenuEntry::submenu(t("tabs.open_tab_group"), groups));
    }
    MenuEntry::submenu(t("common.tabs"), entries)
}

/// "Work", or "Unnamed group" for a group without a name.
pub(crate) fn group_label(name: Option<&GroupName>) -> String {
    name.map_or_else(|| t("tabs.unnamed_group").to_owned(), GroupName::to_string)
}

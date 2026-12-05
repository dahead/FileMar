//! Context menu of the file list, a classic menu in fixed groups: open – clipboard – organize – archive – marks –
//! custom commands – properties for items, view – open – clipboard – organize – marks – custom commands – properties
//! for free space. Entries come from the command registry (label, shortcut, enabled state); what cannot run now and
//! commands this platform does not have are left out. Where the system has its own menu (Windows),
//! "Show more options" and Shift+right click open it.

use super::Root;
use super::command_state::CommandStates;
use super::item_actions::{self, ItemActions};
use super::part::WinRead;
use super::workspace;
use crate::app_state::settings_store::SettingsStore;
use crate::command_menu as fold;
use crate::commands::{COMMANDS, Cmd, Command};
use crate::network::NetworkMonitor;
use crate::widgets::menu::MenuEntry;
use filemar_fs::path::Place;
use filemar_i18n::t;
use filemar_i18n::tr_mark;
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::keys::Key;
use filemar_view::view_cmd::ContextSlot;
use gpui::{App, Context, Pixels, Point, Window};

/// Builds the menu: entries grouped, a separator between groups.
struct MenuBuilder<'a> {
    states: &'a CommandStates<'a>,
    cx: &'a gpui::App,
    entries: Vec<MenuEntry>,
    last_group: Option<u8>,
}

impl MenuBuilder<'_> {
    fn separator_for(&mut self, group: u8) {
        if self.last_group.is_some_and(|g| g != group) {
            self.entries.push(MenuEntry::Separator);
        }
        self.last_group = Some(group);
    }

    /// One command with its shortcut, enabled state and check mark (sort, view, favorite).
    fn command_entry(&self, command: &Command) -> MenuEntry {
        let (entity, cmd) = (self.states.entity().clone(), command.id);
        let mut entry = MenuEntry::item(command.text(), move |window, cx| {
            entity.update(cx, |root, cx| root.run_command(cmd, window, cx));
        })
        .shortcut(crate::commands::keymap::shortcut_label(command.id, self.cx))
        .enabled(self.states.enabled(cmd, self.cx));
        if self.states.checked(cmd, self.cx) == Some(true) {
            entry = entry.checked(true);
        }
        if let Some(color) = cmd.folder_color() {
            entry = entry.dot(color.to_rgba());
        }
        entry
    }

    fn entry(&mut self, group: u8, cmd: Cmd) {
        let command = Command::get(cmd);
        if !command.shown() {
            return;
        }
        self.separator_for(group);
        let entry = self.command_entry(command);
        self.entries.push(entry);
    }

    /// Adds `entry` (a submenu in which nothing can be clicked is left out when the menu opens).
    fn push(&mut self, group: u8, entry: MenuEntry) {
        self.separator_for(group);
        self.entries.push(entry);
    }

    /// A registry submenu (all ready commands with `submenu == name`).
    /// The views' commands for context menu place `slot`, in registry order; those of one submenu as that submenu.
    fn view_entries(&mut self, group: u8, slot: ContextSlot) {
        let mut submenus: Vec<&'static str> = Vec::new();
        for spec in crate::app::views::registry().commands().filter(|c| c.context.contains(&slot)) {
            match spec.submenu {
                Some(name) if !submenus.contains(&name) => {
                    submenus.push(name);
                    self.submenu(group, name);
                }
                Some(_) => {}
                None => self.entry(group, Cmd::ForView(spec.cmd)),
            }
        }
    }

    fn submenu(&mut self, group: u8, name: &'static str) {
        self.submenu_of(group, name, |c| c.submenu == Some(name));
    }

    fn submenu_of(&mut self, group: u8, label: &'static str, filter: impl Fn(&Command) -> bool) {
        let cmds: Vec<&Command> = COMMANDS.iter().filter(|c| c.shown() && filter(c)).collect();
        if !cmds.is_empty() {
            let entry = fold::submenu(label, &cmds, |c| self.command_entry(c));
            self.push(group, entry);
        }
    }

    /// "View ▸": the views as in the menu bar, the data views and the views to explore a folder in submenus of their
    /// own.
    fn view_submenu(&mut self, group: u8) {
        let cmds: Vec<Option<&Command>> =
            COMMANDS.iter().filter(|c| c.shown() && matches!(c.id, Cmd::View(_))).map(Some).collect();
        let entries = fold::fold(&cmds, |c| self.command_entry(c));
        self.push(group, MenuEntry::submenu(t("common.view"), entries));
    }

    /// "Custom commands ▸": the custom commands meant for the context menu that apply to the selection (or the
    /// folder); left out while there is none.
    fn custom_submenu(&mut self, group: u8) {
        let commands = &SettingsStore::read(self.cx).tools.custom_commands;
        let entries: Vec<MenuEntry> = commands
            .iter()
            .filter(|c| c.in_context_menu && !c.program.trim().is_empty())
            .map(|command| {
                let (entity, id) = (self.states.entity().clone(), command.id);
                MenuEntry::item(command.name.clone(), move |window, cx| {
                    entity.update(cx, |root, cx| {
                        root.with_part(item_actions::at, window, cx, |_, wcx| item_actions::run_custom_command(id, wcx))
                    });
                })
                .enabled(item_actions::custom_applies(self.states.read(), command, self.cx))
            })
            .collect();
        if !entries.is_empty() {
            self.push(group, MenuEntry::submenu(t("common.custom_commands"), entries));
        }
    }
}

/// Which context menu the list's items get: the system's where there is one (Shift+right click), or filemar's own.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ItemMenu {
    System,
    Own,
}

/// What the list's context menu shows: the system's menu or the entries.
pub(super) enum ListMenu {
    /// The system's menu for the selection (Shift+right click where there is one).
    Native,
    Entries(Vec<MenuEntry>),
}

/// The list's context menu: the item menu of kind `kind` with a selection, the folder menu without. `items` prefetches the open-with applications and gives the
/// "Open with" submenu. `None` without a list.
pub(super) fn list_menu(
    kind: ItemMenu,
    states: &CommandStates<'_>,
    items: &ItemActions,
    window: &Window,
    cx: &mut Context<Root>,
) -> Option<ListMenu> {
    let read = states.read();
    let list = read.active_list()?;
    let (has_selection, read_only) = (list.read(cx).has_selection(), !list.read(cx).place_is(Place::takes_items));
    if has_selection && kind == ItemMenu::System && !read_only && filemar_platform::ui_thread().native_menu().is_some()
    {
        return Some(ListMenu::Native);
    }
    if has_selection {
        items.prefetch(read, window, cx);
    }
    // A file: the applications for its type; one folder (or free space): the programs chosen for folders.
    let open_with = match item_actions::open_with_folder(read, cx) {
        Some(folder) => Some(item_actions::folder_open_with_menu(&folder, cx)),
        None if has_selection => items.open_with_submenu(read, cx),
        None => None,
    };
    let mut menu = MenuBuilder { states, cx, entries: Vec::new(), last_group: None };
    if has_selection {
        menu.item_menu(open_with);
    } else if read.active_pane().is_some_and(|p| p.read(cx).shown(cx).has_view_targets()) {
        menu.picked_menu();
    } else {
        menu.background_menu(open_with);
    }
    Some(ListMenu::Entries(menu.entries))
}

/// The Menu key or Shift+F10 opens the list's context menu under the cursor row (near the top left of the list when
/// the cursor row is not shown): where, or `None` when the key is not that (or the file operations' dialog or a text
/// field has the keyboard).
pub(super) fn key_anchor(
    e: &gpui::KeyDownEvent,
    ops_dialog: bool,
    read: WinRead<'_>,
    window: &Window,
    cx: &App,
) -> Option<Point<Pixels>> {
    let k = &e.keystroke;
    let m = k.modifiers;
    let menu_key = k.key == "menu" && !m.shift && !m.control && !m.alt;
    let shift_f10 = Key::of(k) == Some(Key::F10) && m.shift && !m.control && !m.alt;
    if !(menu_key || shift_f10) || ops_dialog || super::keyboard::typing(window) {
        return None;
    }
    use filemar_ui_base::theme::metrics as mt;
    let y = mt::TITLE_BAR_HEIGHT + mt::NAV_BAR_HEIGHT + mt::LIST_HEADER_HEIGHT + 32.0;
    let fallback = gpui::point(gpui::px(32.0), gpui::px(y));
    Some(read.active_pane().and_then(|p| p.read(cx).shown(cx).context_anchor()).unwrap_or(fallback))
}

impl MenuBuilder<'_> {
    /// The menu of the selection, always in the same groups and order: open, clipboard, organize, archive, marks,
    /// custom commands, properties. What cannot run on this selection is left out when the menu opens.
    fn item_menu(&mut self, open_with: Option<MenuEntry>) {
        let Some(list) = self.states.read().active_list() else { return };
        let list = list.read(self.cx);
        if list.in_trash() {
            self.entry(0, Cmd::RestoreFromTrash);
            self.entry(0, Cmd::DeletePermanently);
            self.entry(1, Cmd::Copy);
            self.entry(1, Cmd::QuickLook);
            self.entry(2, Cmd::Properties);
            return;
        }
        // Open. The double click action is in bold (Explorer).
        if Command::get(Cmd::Open).shown() {
            self.separator_for(0);
            let entry = self.command_entry(Command::get(Cmd::Open)).bold();
            self.entries.push(entry);
        }
        self.entry(0, Cmd::OpenInNewWindow);
        self.tabs_submenu(0);
        match open_with {
            Some(submenu) if Command::get(Cmd::OpenWith).shown() => self.push(0, submenu),
            _ => self.entry(0, Cmd::OpenWith),
        }
        self.entry(0, Cmd::QuickLook);
        self.entry(0, Cmd::OpenLinkTarget);
        self.entry(0, Cmd::RunAsAdmin);
        self.entry(0, Cmd::OpenInTerminal);
        // The views' commands on items (the FSN view's tree, the first-person view's inventory, the platformer's
        // backpack).
        self.view_entries(0, ContextSlot::Items);
        // Clipboard.
        self.entry(1, Cmd::Cut);
        self.entry(1, Cmd::Copy);
        self.entry(1, Cmd::PasteIntoFolder);
        self.entry(1, Cmd::CopyPath);
        self.entry(1, Cmd::CopyName);
        // Organize.
        self.entry(2, Cmd::Rename);
        self.entry(2, Cmd::Delete);
        // Duplicates of a compare view.
        if list.in_compare_view() {
            self.entry(2, Cmd::ReplaceWithHardLinks);
        }
        self.entry(2, Cmd::CopyTo);
        self.entry(2, Cmd::MoveTo);
        self.entry(2, Cmd::CopyToOtherHalf);
        self.entry(2, Cmd::MoveToOtherHalf);
        self.entry(2, Cmd::AddToShelf);
        self.entry(2, Cmd::CreateShortcut);
        // Archive.
        self.entry(3, Cmd::ExtractHere);
        self.entry(3, Cmd::ExtractTo);
        self.entry(3, Cmd::CompressToZip);
        self.entry(3, Cmd::CompareFiles);
        // In a compare view (left out elsewhere: nothing in it can run).
        self.submenu(3, tr_mark!("cmd.select_duplicates"));
        // A folder can become an rsync pair's local folder.
        if super::clipboard::selected_single_folder(self.states.read().active_pane(), self.cx).is_some() {
            self.entry(3, Cmd::NewSyncPair);
        }
        // Marks. One favorite item offers its removal, anything else is added.
        let (selected, favorites) = super::items::item_favorites(self.states.read(), self.cx);
        if selected == 1 && favorites == 1 {
            self.entry(4, Cmd::RemoveFromFavorites);
        } else {
            self.entry(4, Cmd::AddToFavorites);
        }
        self.submenu(4, tr_mark!("common.folder_color"));
        if list.tags_writable() {
            self.push(4, super::tagging::tags_menu(self.states.read(), self.states.entity(), self.cx));
        }
        self.custom_submenu(5);
        self.network_entry(6);
        if filemar_platform::ui_thread().native_menu().is_some() {
            self.entry(6, Cmd::ShowMoreOptions);
        }
        self.entry(6, Cmd::Properties);
    }

    /// The menu of items picked in the landscape's subfolders (not items of the shown folder): open them, show
    /// where they are, copy their paths.
    fn picked_menu(&mut self) {
        if Command::get(Cmd::Open).shown() {
            self.separator_for(0);
            let entry = self.command_entry(Command::get(Cmd::Open)).bold();
            self.entries.push(entry);
        }
        self.entry(0, Cmd::OpenInNewTab);
        self.entry(0, Cmd::OpenInNewTabGroup);
        self.entry(0, Cmd::OpenInNewWindow);
        self.entry(0, Cmd::OpenFileLocation);
        self.view_entries(0, ContextSlot::Picked);
        self.entry(1, Cmd::CopyPath);
        self.entry(1, Cmd::CopyName);
    }

    /// A network drive or mount selected in This PC: Disconnect, or Reconnect for a remembered drive (like the
    /// navigation pane's menu).
    fn network_entry(&mut self, group: u8) {
        let Some(pane) = self.states.read().active_pane() else { return };
        let list = pane.read(self.cx).shown(self.cx);
        if !matches!(list.place(), Some(filemar_fs::path::Place::ThisPc)) {
            return;
        }
        let [one] = &list.targets().items[..] else { return };
        let path = one.path.clone();
        for entry in super::volumes::volume_entries(&path, &self.states.entity().downgrade(), self.cx) {
            self.push(group, entry);
        }
        let path = &path;
        let snapshot = NetworkMonitor::get(self.cx).snapshot();
        let Some(loc) = snapshot.locations.iter().find(|l| *l.path == **path) else { return };
        let disconnected = loc.kind == filemar_platform::LocationKind::NetworkDrive { connected: false };
        let (path, source) = (loc.path.clone(), loc.network.clone());
        let entry = match source {
            Some(source) if disconnected => MenuEntry::item(t("common.reconnect"), move |_, cx| {
                NetworkMonitor::get(cx).reconnect(path.clone(), source.clone());
            }),
            _ if disconnected => return,
            _ => MenuEntry::item(t("common.disconnect"), move |_, cx| {
                NetworkMonitor::get(cx).disconnect(path.clone());
            }),
        };
        self.push(group, entry);
    }

    /// "Tabs ▸" for the selected folders: new tab, new tab group, one of the window's groups.
    fn tabs_submenu(&mut self, group: u8) {
        let Some(pane) = self.states.read().active_pane() else { return };
        // The list hands out the selected folders as paths: their places are read here, once.
        let paths = pane.read(self.cx).shown(self.cx).selected_folder_paths();
        let places = paths.iter().filter_map(|p| crate::archive::place_of(p)).collect();
        let own = [Cmd::OpenInNewTab, Cmd::OpenInNewTabGroup].map(Command::get);
        let entries = own.iter().filter(|c| c.shown()).map(|c| self.command_entry(c)).collect();
        let entity = self.states.entity().clone();
        let send: crate::tabs::menu::Send = std::rc::Rc::new(move |cmd, window, cx| {
            entity.update(cx, |root, cx| root.with_part(workspace::at, window, cx, |w, wcx| w.tab_cmd(cmd, wcx)))
        });
        let entry = crate::tabs::menu::folder_tabs_menu(self.states.read().tabs(), places, entries, &send);
        self.push(group, entry);
    }

    /// The menu of the shown folder (a click on free space), in fixed groups like the item menu: view, open,
    /// clipboard, organize, comparing with the other list, marks, custom commands, properties.
    fn background_menu(&mut self, open_with: Option<MenuEntry>) {
        let in_trash = self.states.read().active_list().is_some_and(|l| l.read(self.cx).in_trash());
        self.view_submenu(0);
        self.submenu(0, tr_mark!("common.sort_by"));
        self.submenu(0, tr_mark!("common.group_by"));
        // The views' commands on their look (the calendar's date, left out in the other views: nothing in it can
        // run; the FSN view's unprune).
        self.view_entries(0, ContextSlot::Look);
        self.entry(0, Cmd::SaveFolderView);
        self.entry(0, Cmd::ForgetFolderView);
        self.entry(0, Cmd::Refresh);
        if in_trash {
            self.entry(1, Cmd::EmptyTrash);
            return;
        }
        match open_with {
            Some(submenu) if Command::get(Cmd::OpenWith).shown() => self.push(1, submenu),
            _ => self.entry(1, Cmd::OpenWith),
        }
        self.entry(1, Cmd::OpenInTerminal);
        self.entry(1, Cmd::OpenInSystemFileManager);
        self.entry(2, Cmd::Paste);
        self.entry(2, Cmd::ShelfCopyHere);
        self.entry(2, Cmd::ShelfMoveHere);
        self.view_entries(2, ContextSlot::Paste);
        self.entry(2, Cmd::CopyPath);
        self.entry(2, Cmd::CopyName);
        self.submenu_of(3, tr_mark!("common.new"), |c| matches!(c.id, Cmd::NewFolder | Cmd::NewTextDocument));
        self.entry(3, Cmd::SelectAll);
        self.submenu(3, tr_mark!("cmd.select_duplicates"));
        // Inside an rsync pair's folder.
        if super::sync::shown_pair(self.states.read(), self.cx).is_some() {
            self.entry(3, Cmd::SyncNow);
        }
        // Comparing with the other list: on / off, then what it offers (left out while not comparing).
        self.entry(4, Cmd::CompareLists);
        self.entry(4, Cmd::SelectDifferences);
        let options = |c: &Command| c.submenu == Some(tr_mark!("cmd.compare")) && c.part > 0;
        self.submenu_of(4, tr_mark!("cmd.compare_by"), options);
        self.entry(5, Cmd::ToggleFavorite);
        self.custom_submenu(6);
        self.entry(7, Cmd::Properties);
    }
}

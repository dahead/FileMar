//! Context menu of the file list, a classic menu in fixed groups: open – clipboard – organize – archive – marks –
//! custom commands – properties for items, view – open – clipboard – organize – marks – custom commands – properties
//! for free space. Entries come from the command registry (label, shortcut, enabled state); what cannot run now and
//! commands this platform does not have are left out. Where the system has its own menu (Windows),
//! "Show more options" and Shift+right click open it.

use super::Root;
use crate::commands::{COMMANDS, Cmd, Command, fold};
use crate::list::FileList;
use crate::shared::Shared;
use crate::widgets::menu::MenuEntry;
use filemar_core::i18n::t;
use filemar_core::tr_mark;
use gpui::{Context, Entity, Pixels, Point, Window};

/// Builds the menu: entries grouped, a separator between groups.
struct MenuBuilder<'a> {
    root: &'a Root,
    entity: Entity<Root>,
    cx: &'a gpui::App,
    entries: Vec<MenuEntry>,
    last_group: Option<u8>,
    /// For check marks that depend on the window (full screen).
    window: Option<&'a Window>,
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
        let (entity, cmd) = (self.entity.clone(), command.id);
        let mut entry = MenuEntry::item(command.text(), move |window, cx| {
            entity.update(cx, |root, cx| root.run_command(cmd, window, cx));
        })
        .shortcut(command.shortcut_label())
        .enabled(self.root.command_enabled(cmd, self.cx));
        if let Some(window) = self.window
            && self.root.command_checked(cmd, window, self.cx) == Some(true)
        {
            entry = entry.checked(true);
        }
        if let Some(color) = cmd.folder_color() {
            entry = entry.dot(crate::tabs::menu::rgb(color));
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
        let commands = &Shared::get(self.cx).settings.custom_commands;
        let entries: Vec<MenuEntry> = commands
            .iter()
            .enumerate()
            .filter(|(_, c)| c.in_context_menu && !c.program.trim().is_empty())
            .map(|(i, command)| {
                let entity = self.entity.clone();
                MenuEntry::item(command.name.clone(), move |_, cx| {
                    entity.update(cx, |root, cx| root.run_custom_command(i, cx));
                })
                .enabled(self.root.custom_applies(command, self.cx))
            })
            .collect();
        if !entries.is_empty() {
            self.push(group, MenuEntry::submenu(t("common.custom_commands"), entries));
        }
    }
}

impl Root {
    /// Right click (or the Menu key) in the file list at window position `at`: the item menu with a selection,
    /// the folder menu without; Shift+right click on items opens the system's menu where there is one.
    pub fn show_list_context_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let shift = window.modifiers().shift;
        self.list_menu(at, shift, window, cx);
    }

    fn list_menu(&mut self, at: Point<Pixels>, native: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = self.active_list() else { return };
        let (has_selection, read_only) = (list.read(cx).has_selection(), list.read(cx).is_read_only());
        if has_selection && native && !read_only && Shared::get(cx).platform.capabilities().native_menu {
            self.show_native_menu(window, cx);
            return;
        }
        if has_selection {
            self.prefetch_open_with(cx);
        }
        // A file: the applications for its type; one folder (or free space): the programs chosen for folders.
        let open_with = match self.open_with_folder(cx) {
            Some(folder) => Some(self.folder_open_with_menu(&folder, cx)),
            None if has_selection => self.open_with_submenu(cx),
            None => None,
        };
        let mut menu = MenuBuilder {
            root: self,
            entity: cx.entity(),
            cx,
            entries: Vec::new(),
            last_group: None,
            window: Some(window),
        };
        if has_selection {
            menu.item_menu(open_with);
        } else if self.active_list().is_some_and(|l| l.read(cx).has_picked()) {
            menu.picked_menu();
        } else {
            menu.background_menu(open_with);
        }
        let entries = menu.entries;
        self.open_menu(entries, at, window, cx);
    }

    /// The Menu key or Shift+F10 opens the list's context menu under the cursor row (near the top left of the list
    /// when the cursor row is not shown). Returns whether the key was taken.
    pub(super) fn context_menu_key(
        &mut self,
        e: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let k = &e.keystroke;
        let m = k.modifiers;
        let menu_key = k.key == "menu" && !m.shift && !m.control && !m.alt;
        let shift_f10 = k.key == "f10" && m.shift && !m.control && !m.alt;
        if !(menu_key || shift_f10) || self.fops.dialog.is_some() || super::keyboard::typing(window) {
            return false;
        }
        use crate::theme::metrics as mt;
        let y = mt::TITLE_BAR_HEIGHT + mt::NAV_BAR_HEIGHT + mt::LIST_HEADER_HEIGHT + 32.0;
        let fallback = gpui::point(gpui::px(32.0), gpui::px(y));
        let at = self.active_list().and_then(|l| l.read(cx).context_anchor()).unwrap_or(fallback);
        self.list_menu(at, false, window, cx);
        cx.stop_propagation();
        true
    }

    /// Whether `cmd` can run now (menus leave it out, toolbars gray it out).
    pub(super) fn ops_command_enabled(&self, cmd: Cmd, cx: &gpui::App) -> bool {
        let list = self.active_list();
        let list = list.as_ref().map(|l| l.read(cx));
        // A tab without a list (a shell tab) has neither items nor a folder: the file commands cannot run there.
        let read_only = list.is_none_or(FileList::is_read_only);
        let on = |test: fn(&FileList) -> bool| list.is_some_and(test);
        let selected = |l: &FileList| l.has_selection();
        let removable = |l: &FileList| l.has_selection() && l.items_removable();
        match cmd {
            Cmd::Undo => self.can_undo(),
            Cmd::Redo => self.can_redo(),
            Cmd::Rename => !read_only && on(|l| l.has_selection() && l.deep_count() == 0),
            Cmd::Delete | Cmd::DeletePermanently | Cmd::Cut => on(removable),
            Cmd::Paste | Cmd::NewFolder | Cmd::NewTextDocument | Cmd::FolderColor(_) | Cmd::PasteIntoFolder
                if read_only =>
            {
                false
            }
            Cmd::ExtractHere | Cmd::ExtractTo => on(FileList::can_extract),
            Cmd::RunAsAdmin => !read_only && on(|l| l.selected_count() == 1 && l.selected_folders() == 0),
            Cmd::OpenWith => !read_only && on(|l| l.selected_count() <= 1),
            Cmd::OpenInSystemFileManager | Cmd::OpenInTerminal => !read_only,
            // The system knows nothing of items on a server or in an archive.
            Cmd::ShowMoreOptions => on(FileList::has_local_items),
            Cmd::CompressToZip | Cmd::CreateShortcut => !read_only && on(selected),
            Cmd::Copy | Cmd::Open | Cmd::CopyTo => on(selected),
            Cmd::CopyToOtherHalf => self.other_half_folder().is_some() && on(selected),
            Cmd::MoveToOtherHalf => self.other_half_folder().is_some() && on(removable),
            Cmd::MoveTo => on(removable),
            Cmd::PasteIntoFolder => self.selected_single_folder(cx).is_some(),
            Cmd::OpenInNewTab | Cmd::OpenInNewTabGroup | Cmd::FolderColor(_) => on(|l| l.selected_folders() > 0),
            _ => true,
        }
    }
}

impl MenuBuilder<'_> {
    /// The menu of the selection, always in the same groups and order: open, clipboard, organize, archive, marks,
    /// custom commands, properties. What cannot run on this selection is left out when the menu opens.
    fn item_menu(&mut self, open_with: Option<MenuEntry>) {
        let Some(list) = self.root.active_list() else { return };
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
        // The FSN view's tree.
        self.entry(0, Cmd::FsnPrune);
        self.entry(0, Cmd::FsnUnprune);
        // The first-person view's inventory.
        self.entry(0, Cmd::FpsPickUp);
        // The platformer view's backpack.
        self.entry(0, Cmd::PlatPickUp);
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
        if self.root.selected_single_folder(self.cx).is_some() {
            self.entry(3, Cmd::NewSyncPair);
        }
        // Marks. One favorite item offers its removal, anything else is added.
        let (selected, favorites) = self.root.selected_favorites(self.cx);
        if selected == 1 && favorites == 1 {
            self.entry(4, Cmd::RemoveFromFavorites);
        } else {
            self.entry(4, Cmd::AddToFavorites);
        }
        self.submenu(4, tr_mark!("common.folder_color"));
        if list.tags_writable() {
            self.push(4, super::tagging::tags_menu(self.root, &self.entity, self.cx));
        }
        self.custom_submenu(5);
        self.network_entry(6);
        if Shared::get(self.cx).platform.capabilities().native_menu {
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
        self.entry(0, Cmd::FsnPrune);
        self.entry(0, Cmd::FsnUnprune);
        self.entry(1, Cmd::CopyPath);
        self.entry(1, Cmd::CopyName);
    }

    /// A network drive or mount selected in This PC: Disconnect, or Reconnect for a remembered drive (like the
    /// navigation pane's menu).
    fn network_entry(&mut self, group: u8) {
        let Some(list) = self.root.active_list() else { return };
        let list = list.read(self.cx);
        if !filemar_core::virtual_folder::is_this_pc(list.folder()) {
            return;
        }
        let [(path, _)] = &list.selected_items()[..] else { return };
        let path = path.clone();
        for entry in Root::volume_entries(&path, &self.entity.downgrade(), self.cx) {
            self.push(group, entry);
        }
        let path = &path;
        let shared = Shared::get(self.cx);
        let snapshot = shared.network.snapshot();
        let Some(loc) = snapshot.locations.iter().find(|l| l.path == *path) else { return };
        let disconnected = loc.kind == filemar_platform::LocationKind::NetworkDrive { connected: false };
        let (path, remote) = (loc.path.clone(), loc.remote.clone());
        let entry = match remote {
            Some(remote) if disconnected => MenuEntry::item(t("common.reconnect"), move |_, cx| {
                let shared = Shared::get(cx);
                shared.network.connect(shared.platform, path.clone(), Some(remote.clone()));
            }),
            _ if disconnected => return,
            _ => MenuEntry::item(t("common.disconnect"), move |_, cx| {
                let shared = Shared::get(cx);
                shared.network.connect(shared.platform, path.clone(), None);
            }),
        };
        self.push(group, entry);
    }

    /// "Tabs ▸" for the selected folders: new tab, new tab group, one of the window's groups.
    fn tabs_submenu(&mut self, group: u8) {
        let Some(list) = self.root.active_list() else { return };
        let paths = list.read(self.cx).selected_folder_paths();
        let own = [Cmd::OpenInNewTab, Cmd::OpenInNewTabGroup].map(Command::get);
        let entries = own.iter().filter(|c| c.shown()).map(|c| self.command_entry(c)).collect();
        let entity = self.entity.clone();
        let send: crate::tabs::menu::Send =
            std::rc::Rc::new(move |cmd, window, cx| entity.update(cx, |root, cx| root.tab_cmd(cmd, window, cx)));
        let entry = crate::tabs::menu::folder_tabs_menu(&self.root.tabs, &paths, entries, &send);
        self.push(group, entry);
    }

    /// The menu of the shown folder (a click on free space), in fixed groups like the item menu: view, open,
    /// clipboard, organize, comparing with the other list, marks, custom commands, properties.
    fn background_menu(&mut self, open_with: Option<MenuEntry>) {
        let in_trash = self.root.active_list().is_some_and(|l| l.read(self.cx).in_trash());
        self.view_submenu(0);
        self.submenu(0, tr_mark!("common.sort_by"));
        self.submenu(0, tr_mark!("common.group_by"));
        // The calendar's date (left out in the other views: nothing in it can run).
        self.submenu(0, tr_mark!("cmd.calendar_date"));
        self.entry(0, Cmd::SaveFolderView);
        self.entry(0, Cmd::ForgetFolderView);
        self.entry(0, Cmd::FsnUnprune);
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
        self.entry(2, Cmd::FpsDrop(false));
        self.entry(2, Cmd::FpsDrop(true));
        self.entry(2, Cmd::FpsEmptyInventory);
        self.entry(2, Cmd::PlatDrop(false));
        self.entry(2, Cmd::PlatDrop(true));
        self.entry(2, Cmd::PlatEmptyBackpack);
        self.entry(2, Cmd::PlatThrowAway);
        self.entry(2, Cmd::CopyPath);
        self.entry(2, Cmd::CopyName);
        self.submenu_of(3, tr_mark!("common.new"), |c| matches!(c.id, Cmd::NewFolder | Cmd::NewTextDocument));
        self.entry(3, Cmd::SelectAll);
        self.submenu(3, tr_mark!("cmd.select_duplicates"));
        // Inside an rsync pair's folder.
        if self.root.shown_sync_pair(self.cx).is_some() {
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

//! Context menu of the file list, lean like FileMan's: Open – Clipboard – Edit – Organize – Details for items,
//! View – Clipboard/New – Organize for free space. Entries come from the command registry (label, shortcut,
//! enabled state); commands that are not ready yet are left out. Where the system has its own menu (Windows),
//! "Show more options" and Shift+right click open it.

use super::Root;
use crate::commands::{COMMANDS, Cmd, Command};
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
    /// What the level of a plugin's root offers while the list shows one: its commands only.
    level: Option<crate::plugins::vfs::offers::Offered>,
    /// The menu of selected nodes: commands their types do not allow are left out, not disabled.
    nodes: bool,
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
        let mut entry = MenuEntry::item(self.root.command_text(cmd, self.cx), move |window, cx| {
            entity.update(cx, |root, cx| root.run_command(cmd, window, cx));
        })
        .shortcut(command.shortcut_label_in(self.root.second.is_some()))
        .enabled(self.root.command_enabled(cmd, self.cx));
        if let Some(window) = self.window
            && self.root.command_checked(cmd, window, self.cx) == Some(true)
        {
            entry = entry.checked(true);
        }
        entry
    }

    /// Whether `command` is in this menu: ready, offered where the list is, and for selected nodes allowed by
    /// their types.
    fn shows(&self, command: &Command) -> bool {
        command.shown()
            && self.level.as_ref().is_none_or(|o| self.root.offered_by(o, command.id, self.cx))
            && (!self.nodes || self.root.command_enabled(command.id, self.cx))
    }

    fn entry(&mut self, group: u8, cmd: Cmd) {
        let command = Command::get(cmd);
        if !self.shows(command) {
            return;
        }
        self.separator_for(group);
        let entry = self.command_entry(command);
        self.entries.push(entry);
    }

    fn push(&mut self, group: u8, entry: MenuEntry) {
        self.separator_for(group);
        self.entries.push(entry);
    }

    /// A registry submenu (all ready commands with `submenu == name`).
    fn submenu(&mut self, group: u8, name: &'static str) {
        self.submenu_of(group, name, |c| c.submenu == Some(name));
    }

    fn submenu_of(&mut self, group: u8, label: &'static str, filter: impl Fn(&Command) -> bool) {
        let entries: Vec<MenuEntry> =
            COMMANDS.iter().filter(|c| filter(c) && self.shows(c)).map(|c| self.command_entry(c)).collect();
        if !entries.is_empty() {
            self.push(group, MenuEntry::Submenu { label: t(label).into(), entries });
        }
    }

    /// The custom commands meant for the context menu that apply to the selection (or the folder); none in a
    /// plugin's level, whose nodes no program opens.
    fn custom_entries(&mut self, group: u8) {
        if self.level.is_some() {
            return;
        }
        let commands = &Shared::get(self.cx).settings.custom_commands;
        for (i, command) in commands.iter().enumerate() {
            if command.in_context_menu && self.root.custom_applies(command, self.cx) {
                let entity = self.entity.clone();
                let entry = MenuEntry::item(command.name.clone(), move |_, cx| {
                    entity.update(cx, |root, cx| root.run_custom_command(i, cx));
                });
                self.push(group, entry);
            }
        }
    }
}

impl MenuBuilder<'_> {
    /// The plugins' entries for the selection (`items`; drives in This PC) or the folder background.
    fn plugin_entries(&mut self, group: u8, items: bool) {
        use crate::plugins::registry::MenuTarget;
        let Some(list) = self.root.active_list() else { return };
        let list = list.read(self.cx);
        let selected = if items { list.selected_items() } else { Vec::new() };
        let node_types = if items { list.selected_node_types() } else { Vec::new() };
        let nodes_of = filemar_core::virtual_folder::vfs_level(list.folder()).map(|level| level.plugin);
        let level = self.level.as_ref();
        let level_items = level.map(|o| (o.plugin.as_str(), &o.profile.offers.background_items[..]));
        let target = match (items, level_items) {
            // A level's background holds the entries its profile names.
            (false, Some((plugin, items))) => MenuTarget::LevelBackground { plugin, items },
            (false, None) => MenuTarget::Background,
            // Nodes are their plugin's: its entries for their node types.
            (true, _) if nodes_of.is_some() => MenuTarget::Nodes { plugin: nodes_of.unwrap_or(""), types: &node_types },
            (true, _) if filemar_core::virtual_folder::is_this_pc(list.folder()) => {
                MenuTarget::Drive(super::plugin_glue::drives_flag(&selected, self.cx))
            }
            (true, _) => MenuTarget::Items(&selected),
        };
        for entry in super::plugin_glue::menu_entries(&self.entity.downgrade(), target, None, self.cx) {
            self.push(group, entry);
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
        let has_selection = list.read(cx).has_selection();
        if has_selection && native && Shared::get(cx).platform.capabilities().native_menu {
            self.show_native_menu(window, cx);
            return;
        }
        if has_selection {
            self.prefetch_open_with(cx);
        }
        let entries = self.list_menu_entries(window, cx);
        self.open_menu(entries, at, window, cx);
    }

    /// The entries of the list's context menu: the item menu with a selection, the folder menu without.
    pub(super) fn list_menu_entries(&self, window: &Window, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let has_selection = self.active_list().is_some_and(|l| l.read(cx).has_selection());
        let open_with = if has_selection { self.open_with_submenu(cx) } else { None };
        let level = self.level_offers(cx);
        let nodes = has_selection && self.active_list().is_some_and(|l| l.read(cx).has_selected_nodes());
        let mut menu = MenuBuilder {
            root: self,
            entity: cx.entity(),
            cx,
            entries: Vec::new(),
            last_group: None,
            window: Some(window),
            level,
            nodes,
        };
        if has_selection {
            menu.item_menu(open_with);
        } else {
            menu.background_menu();
        }
        menu.entries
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

    /// Whether `cmd` can run now (context-dependent commands are disabled, not hidden).
    pub(super) fn ops_command_enabled(&self, cmd: Cmd, cx: &gpui::App) -> bool {
        let Some(list) = self.active_list() else { return true };
        let list = list.read(cx);
        let read_only = list.is_read_only();
        let no_new = !list.accepts_new_items();
        match cmd {
            Cmd::Undo => self.can_undo(),
            Cmd::Redo => self.can_redo(),
            Cmd::Delete | Cmd::DeletePermanently | Cmd::Cut | Cmd::Rename => {
                list.may_change_selected(crate::list::change_capability(cmd))
            }
            Cmd::Paste
            | Cmd::PasteAsLink
            | Cmd::PasteAsHardLink
            | Cmd::NewFolder
            | Cmd::NewTextDocument
            | Cmd::FolderColor(_)
            | Cmd::PasteIntoFolder
                if no_new =>
            {
                false
            }
            Cmd::ExtractHere | Cmd::ExtractTo => list.selected_archives() > 0,
            Cmd::OpenWith | Cmd::RunAsAdmin => list.selected_count() == 1 && list.selected_folders() == 0 && !read_only,
            Cmd::OpenInSystemFileManager | Cmd::OpenInTerminal => !no_new,
            Cmd::CompressToZip | Cmd::CreateShortcut => list.has_selection() && !no_new,
            Cmd::Copy | Cmd::Open => list.has_selection(),
            Cmd::CopyToSecondList => self.second_list_folder(cx).is_some() && list.has_selection(),
            Cmd::MoveToSecondList => self.second_list_folder(cx).is_some() && list.has_selection() && !read_only,
            Cmd::PasteIntoFolder => self.selected_single_folder(cx).is_some(),
            Cmd::OpenInNewTab => list.selected_folders() > 0,
            Cmd::FolderColor(_) => list.selected_folders() > 0,
            _ => true,
        }
    }
}

impl MenuBuilder<'_> {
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
        let (folders, count, files, zips) =
            (list.selected_folders(), list.selected_count(), list.selected_files(), list.selected_archives());
        // The double click action, in bold (Explorer).
        if self.shows(Command::get(Cmd::Open)) {
            self.separator_for(0);
            let entry = self.command_entry(Command::get(Cmd::Open)).bold();
            self.entries.push(entry);
        }
        // Folders, and nodes that their plugin opens.
        if folders > 0 || list.selected_nodes_can(filemar_plugin_api::abi::CAN_ACTIVATE) {
            self.entry(0, Cmd::OpenInNewTab);
            self.entry(0, Cmd::OpenInNewWindow);
        }
        match open_with {
            Some(submenu) if self.shows(Command::get(Cmd::OpenWith)) => self.push(0, submenu),
            _ => self.entry(0, Cmd::OpenWith),
        }
        self.entry(0, Cmd::QuickLook);
        if list.can_open_location() {
            self.entry(0, Cmd::OpenFileLocation);
        }
        if list.selected_link() {
            self.entry(0, Cmd::OpenLinkTarget);
        }
        self.entry(1, Cmd::Cut);
        self.entry(1, Cmd::Copy);
        if self.root.selected_single_folder(self.cx).is_some() {
            self.entry(1, Cmd::PasteIntoFolder);
        }
        self.entry(1, Cmd::CopyPath);
        self.submenu(1, tr_mark!("Copy path as"));
        if files > 0 {
            self.entry(1, Cmd::CopyHash);
        }
        self.entry(2, Cmd::Rename);
        self.entry(2, Cmd::Delete);
        if zips > 0 {
            self.entry(2, Cmd::ExtractHere);
            self.entry(2, Cmd::ExtractTo);
        }
        self.entry(2, Cmd::CompressToZip);
        self.entry(2, Cmd::CreateShortcut);
        if self.root.second_list_folder(self.cx).is_some() {
            self.entry(2, Cmd::CopyToSecondList);
            self.entry(2, Cmd::MoveToSecondList);
        }
        // Like FileMan: one favorite item offers its removal, anything else is added.
        let (selected, favorites) = self.root.selected_favorites(self.cx);
        if selected == 1 && favorites == 1 {
            self.entry(3, Cmd::RemoveFromFavorites);
        } else {
            self.entry(3, Cmd::AddToFavorites);
        }
        if folders > 0 && folders == count {
            self.submenu(3, tr_mark!("Folder color"));
        }
        self.custom_entries(4);
        self.plugin_entries(4, true);
        self.network_entry(4);
        if Shared::get(self.cx).platform.capabilities().native_menu {
            self.entry(5, Cmd::ShowMoreOptions);
        }
        self.entry(5, Cmd::Properties);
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
            Some(remote) if disconnected => MenuEntry::item(t("Reconnect"), move |_, cx| {
                let shared = Shared::get(cx);
                shared.network.connect(shared.platform, path.clone(), Some(remote.clone()));
            }),
            _ if disconnected => return,
            _ => MenuEntry::item(t("Disconnect"), move |_, cx| {
                let shared = Shared::get(cx);
                shared.network.connect(shared.platform, path.clone(), None);
            }),
        };
        self.push(group, entry);
    }

    fn background_menu(&mut self) {
        if self.root.active_list().is_some_and(|l| l.read(self.cx).in_trash()) {
            self.submenu_of(0, tr_mark!("View"), |c| matches!(c.id, Cmd::View(_)));
            self.submenu(0, tr_mark!("Sort by"));
            self.entry(0, Cmd::Refresh);
            self.entry(1, Cmd::EmptyTrash);
            return;
        }
        self.submenu_of(0, tr_mark!("View"), |c| matches!(c.id, Cmd::View(_)));
        self.submenu(0, tr_mark!("Sort by"));
        self.entry(0, Cmd::Refresh);
        self.entry(1, Cmd::Paste);
        self.submenu(1, tr_mark!("Paste special"));
        if self.root.in_node_list(self.cx) {
            // What can be created in a plugin's container are the node types its type lists, or what its plugin
            // makes in the place of "New".
            let entries = self.root.new_node_entries(&self.entity, self.cx);
            if !entries.is_empty() {
                self.push(1, MenuEntry::Submenu { label: t("New").into(), entries });
            } else if self.root.takeover_key(Cmd::NewFolder, self.cx).is_some() {
                self.entry(1, Cmd::NewFolder);
            }
        } else {
            self.submenu_of(1, tr_mark!("New"), |c| matches!(c.id, Cmd::NewFolder | Cmd::NewTextDocument));
        }
        self.entry(1, Cmd::CopyPath);
        self.submenu(1, tr_mark!("Copy path as"));
        self.entry(2, Cmd::ToggleFavorite);
        self.entry(2, Cmd::OpenInSystemFileManager);
        self.entry(2, Cmd::OpenInTerminal);
        self.custom_entries(3);
        self.plugin_entries(3, false);
        self.entry(4, Cmd::Properties);
    }
}

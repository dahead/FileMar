//! Context menu of the file list and of the navigation pane's rows, a menu in fixed groups: open – clipboard –
//! organize – archive – marks – more and properties for items, view – open – clipboard – organize – comparing –
//! marks – more and properties for free space. What is needed often stands in the menu itself; submenus only offer a choice from a list (open with,
//! tabs, colors, tags, custom commands, views), and the one submenu "More" holds what is needed seldom. Entries come
//! from the command registry (label, shortcut, enabled state); what cannot run now and commands this platform does
//! not have are left out. Where the system has its own menu (Windows), "Show more options" in "More" and Shift+right
//! click open it.
//!
//! The item menu also serves a row of the navigation pane (a folder, drive, location or favorite file): its
//! `MenuTarget` says whether a command can run on the selection or on the row and runs it there, and a row adds its
//! own entries (expand, move, connection, drive, sync pair) in their places.
//!
//! The menu comes in the two layouts of the setting `ContextMenuStyle`, built from one description. Classic shows
//! every command as a line of text. Modern starts with cut, copy, paste, rename and delete as a row of icons, shows
//! commands that belong together as one row of buttons ("To folder … [Copy] [Move]") and the folder colors as a row
//! of dots.

use super::Root;
use super::command_state::CommandStates;
use super::item_actions::{self, ItemActions};
use super::menu_target::{MenuTarget, OwnSlot, RowEntries};
use super::part::WinRead;
use super::workspace;
use crate::app_state::settings_store::SettingsStore;
use crate::command_menu::{self as fold, MenuSlot};
use crate::commands::{COMMANDS, Cmd, Command, Submenu};
use crate::sidebar::Row;
use crate::widgets::context_press::MenuSubject;
use crate::widgets::glyph_icon;
use filemar_core::settings::ContextMenuStyle;
use filemar_i18n::{t, tr_mark};
use filemar_ui_base::color::RgbExt as _;
use filemar_view::item_targets::PickMenu;
use filemar_view::view_cmd::ContextSlot;
use filemar_view::view_submenu::ViewSubmenu;
use gpui::{App, Context, Entity, Pixels, Point, Window};
use gpui_popup_menu::{ChoiceFace, MenuChoice, MenuEntry, MenuItem};

/// Builds the menu: entries grouped, a separator between groups.
struct MenuBuilder<'a> {
    style: ContextMenuStyle,
    /// What the commands act on: the list's selection, or a row of the navigation pane.
    target: MenuTarget<'a>,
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
        self.command_item(command).into()
    }

    /// [`Self::command_entry`] before it goes into the menu, for an entry that stands out.
    fn command_item(&self, command: &Command) -> MenuItem {
        let cmd = command.id;
        let mut entry = fold::item(command, self.target.run(cmd), self.cx).enabled(self.target.enabled(cmd, self.cx));
        if self.target.checked(cmd, self.cx) == Some(true) {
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

    /// The views' commands for context menu place `slot`, in registry order; those of one submenu as that submenu.
    fn view_entries(&mut self, group: u8, slot: ContextSlot) {
        let mut submenus: Vec<ViewSubmenu> = Vec::new();
        for spec in crate::app::views::registry().commands().filter(|c| c.context.contains(&slot)) {
            match spec.submenu {
                Some(submenu) if !submenus.contains(&submenu) => {
                    submenus.push(submenu);
                    self.submenu(group, Submenu::View(submenu));
                }
                Some(_) => {}
                None => self.entry(group, Cmd::ForView(spec.cmd)),
            }
        }
    }

    /// The table's `submenu`, with every shown command in it.
    fn submenu(&mut self, group: u8, submenu: Submenu) {
        if submenu == Submenu::SortBy {
            let cmds: Vec<&Command> = COMMANDS.iter().filter(|c| c.shown() && c.submenu == Some(submenu)).collect();
            let cmds = super::sort_menu::with_columns(&cmds, &super::sort_menu::columns(self.target.read(), self.cx));
            let entry = fold::submenu(submenu.text(), &cmds, |c| self.command_entry(c));
            return self.push(group, entry);
        }
        self.submenu_of(group, submenu.text(), |c| c.submenu == Some(submenu));
    }

    /// A submenu named `text` (in the UI language) of the shown commands `filter` picks, in table order.
    fn submenu_of(&mut self, group: u8, text: &str, filter: impl Fn(&Command) -> bool) {
        let cmds: Vec<&Command> = COMMANDS.iter().filter(|c| c.shown() && filter(c)).collect();
        if !cmds.is_empty() {
            let entry = fold::submenu(text, &cmds, |c| self.command_entry(c));
            self.push(group, entry);
        }
    }

    /// The entries of the shown commands among `cmds`.
    fn entries_of(&self, cmds: &[Cmd]) -> Vec<MenuEntry> {
        cmds.iter().map(|&cmd| Command::get(cmd)).filter(|c| c.shown()).map(|c| self.command_entry(c)).collect()
    }

    /// `command` as one of a row's choices, labeled `label` and drawn as `face`: it runs the command, can be chosen
    /// while the command can run, and is the current one while the command is checked.
    fn choice(&self, command: &Command, label: &str, face: ChoiceFace) -> MenuChoice {
        let cmd = command.id;
        MenuChoice::new(label.to_owned(), face, self.target.run(cmd))
            .enabled(self.target.enabled(cmd, self.cx))
            .current(self.target.checked(cmd, self.cx) == Some(true))
    }

    /// Commands that belong together: in the modern menu one row named by the message id `label`, each command a
    /// button with the short word its message id gives; in the classic menu one entry each, worded in full.
    fn together(&self, label: &'static str, cmds: &[(Cmd, &'static str)]) -> Vec<MenuEntry> {
        match self.style {
            ContextMenuStyle::Classic => self.entries_of(&cmds.iter().map(|(cmd, _)| *cmd).collect::<Vec<_>>()),
            ContextMenuStyle::Modern => {
                let shown = cmds.iter().map(|&(cmd, word)| (Command::get(cmd), word)).filter(|(c, _)| c.shown());
                let choices: Vec<MenuChoice> =
                    shown.map(|(c, word)| self.choice(c, t(word), ChoiceFace::Word)).collect();
                match choices.is_empty() {
                    true => Vec::new(),
                    false => vec![MenuEntry::Choices { label: Some(t(label).into()), choices }],
                }
            }
        }
    }

    /// Adds `entries` to group `group`.
    fn push_all(&mut self, group: u8, entries: Vec<MenuEntry>) {
        for entry in entries {
            self.push(group, entry);
        }
    }

    /// The modern menu's first row: `cmds` as icons over the label of the command each is `shown_as` (pasting into
    /// the selected folder reads "Paste").
    fn icon_row(&mut self, group: u8, cmds: &[(Cmd, Cmd)]) {
        let choices: Vec<MenuChoice> = cmds
            .iter()
            .map(|&(cmd, shown_as)| (Command::get(cmd), Command::get(shown_as)))
            .filter(|(c, _)| c.shown())
            .filter_map(|(c, shown_as)| {
                Some(self.choice(c, shown_as.text(), ChoiceFace::Icon(glyph_icon(shown_as.glyph?))))
            })
            .collect();
        if !choices.is_empty() {
            self.push(group, MenuEntry::Choices { label: None, choices });
        }
    }

    /// The folder colors: a submenu in the classic menu, a row of dots in the modern one.
    fn folder_colors(&mut self, group: u8) {
        match self.style {
            ContextMenuStyle::Classic => self.submenu(group, Submenu::FolderColor),
            ContextMenuStyle::Modern => {
                let colors = COMMANDS.iter().filter(|c| c.shown() && c.submenu == Some(Submenu::FolderColor));
                let face = |c: &Command| match c.id {
                    Cmd::PickFolderColor => ChoiceFace::AnyColor,
                    id => ChoiceFace::Swatch(id.folder_color().map(|rgb| rgb.to_rgba().into())),
                };
                let choices: Vec<MenuChoice> = colors.map(|c| self.choice(c, c.text(), face(c))).collect();
                if !choices.is_empty() {
                    let label = Some(Submenu::FolderColor.text().to_owned().into());
                    self.push(group, MenuEntry::Choices { label, choices });
                }
            }
        }
    }

    /// "More ▸": what is needed seldom, `parts` with a separator between them; left out while nothing in it can
    /// be chosen.
    fn more_submenu(&mut self, group: u8, parts: Vec<Vec<MenuEntry>>) {
        let mut entries = Vec::new();
        for part in parts {
            entries.push(MenuEntry::Separator);
            entries.extend(part);
        }
        self.push(group, gpui_popup_menu::Submenu::new(t("common.more"), entries).into());
    }

    /// "View ▸": the views as in the menu bar, the data views and the views to explore a folder in submenus of their
    /// own.
    fn view_submenu(&mut self, group: u8) {
        let cmds: Vec<MenuSlot<&Command>> =
            COMMANDS.iter().filter(|c| c.shown() && matches!(c.id, Cmd::View(_))).map(MenuSlot::Command).collect();
        let entries = fold::fold(&cmds, |c| self.command_entry(c));
        self.push(group, gpui_popup_menu::Submenu::new(t("common.view"), entries).into());
    }

    /// The target's own entries at `slot`, in group `group`.
    fn own_entries(&mut self, group: u8, slot: OwnSlot) {
        let entries = self.target.own_entries(slot, self.cx);
        self.push_all(group, entries);
    }

    /// "Custom commands ▸" and "Tags ▸" where the target has them.
    fn push_some(&mut self, group: u8, entry: Option<MenuEntry>) {
        if let Some(entry) = entry {
            self.push(group, entry);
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

/// The list's context menu: the item menu of kind `kind` with a selection, the folder menu without. `items` gives
/// the "Open with" submenu (reading the applications for a file type the first time). `None` without a list.
pub(super) fn list_menu(
    kind: ItemMenu,
    states: &CommandStates<'_>,
    items: &ItemActions,
    window: &Window,
    cx: &mut Context<Root>,
) -> Option<ListMenu> {
    let read = states.read();
    let list = read.active_list()?;
    let picked = read.active_pane().and_then(|p| p.read(cx).shown(cx).pick_menu());
    let has_items = list.read(cx).has_selection() || picked == Some(PickMenu::Items);
    let items_in = read.active_pane().and_then(|p| p.read(cx).shown(cx).items_place());
    let read_only = !items_in.is_some_and(|place| place.takes_items());
    if has_items && kind == ItemMenu::System && !read_only && filemar_platform::ui_thread().native_menu().is_some() {
        return Some(ListMenu::Native);
    }
    // A file: the applications for its type; one folder (or free space): the programs chosen for folders.
    let open_with = match item_actions::open_with_folder(read, cx) {
        Some(folder) => Some(item_actions::folder_open_with_menu(&folder, cx)),
        None if has_items => items.open_with_submenu(read, window, cx),
        None => None,
    };
    let style = SettingsStore::read(cx).appearance.context_menu;
    let target = MenuTarget::Selection(states);
    let mut menu = MenuBuilder { style, target, cx, entries: Vec::new(), last_group: None };
    if has_items {
        menu.item_menu(open_with);
    } else if picked == Some(PickMenu::Places) {
        menu.picked_menu();
    } else {
        menu.background_menu(open_with);
    }
    Some(ListMenu::Entries(menu.entries))
}

/// The menu of a navigation pane row that stands for a folder, drive, location or favorite file: the item menu of
/// the list's selection, acting on the row, with the row's `own` entries; `open_with` holds the programs chosen for
/// folders.
pub(super) fn row_item_menu(
    row: &Row,
    read: WinRead<'_>,
    own: RowEntries,
    open_with: Option<MenuEntry>,
    entity: Entity<Root>,
    cx: &App,
) -> Vec<MenuEntry> {
    let style = SettingsStore::read(cx).appearance.context_menu;
    let target = MenuTarget::Row { row, read, entity, own };
    let mut menu = MenuBuilder { style, target, cx, entries: Vec::new(), last_group: None };
    menu.item_menu(open_with);
    menu.entries
}

/// What the active list's context menu is about: its chosen items in view.
pub(super) fn list_subject(read: WinRead<'_>, cx: &App) -> MenuSubject {
    let chosen = read.active_pane().map(|p| p.read(cx).shown(cx).chosen_rects()).unwrap_or_default();
    MenuSubject::drawn_in(chosen)
}

/// The context menu key (the Menu key or Shift+F10) opens the list's context menu under the cursor row (near the top
/// left of the list when the cursor row is not shown): where, or `None` while the file operations' dialog or a text
/// field has the keyboard.
pub(super) fn key_anchor(ops_dialog: bool, read: WinRead<'_>, window: &Window, cx: &App) -> Option<Point<Pixels>> {
    if ops_dialog || super::keyboard::typing(window) {
        return None;
    }
    use filemar_ui_base::theme::metrics as mt;
    let y = super::title_bar::height_in(window, cx) + mt::NAV_BAR_HEIGHT + mt::LIST_HEADER_HEIGHT + 32.0;
    let fallback = gpui::point(gpui::px(32.0), gpui::px(y));
    Some(read.active_pane().and_then(|p| p.read(cx).shown(cx).context_anchor()).unwrap_or(fallback))
}

impl MenuBuilder<'_> {
    /// The menu of the selection, always in the same groups and order: open, clipboard, organize, archive, marks
    /// with the custom commands, more and properties. What cannot run on this selection is left out when the menu
    /// opens.
    fn item_menu(&mut self, open_with: Option<MenuEntry>) {
        if self.target.in_trash(self.cx) {
            self.entry(0, Cmd::RestoreFromTrash);
            self.entry(0, Cmd::DeletePermanently);
            self.entry(1, Cmd::Copy);
            self.entry(1, Cmd::QuickLook);
            self.entry(2, Cmd::Properties);
            return;
        }
        // Folders are opened in a terminal, files looked at: the one stands in the menu, the other in "More".
        let (quick, other_quick) = match self.target.folders_only(self.cx) {
            true => (Cmd::OpenInTerminal, Cmd::QuickLook),
            false => (Cmd::QuickLook, Cmd::OpenInTerminal),
        };
        // The modern menu starts with the commands used most, as icons.
        if self.style == ContextMenuStyle::Modern {
            let same = |cmd| (cmd, cmd);
            let paste = (Cmd::PasteIntoFolder, Cmd::Paste);
            self.icon_row(0, &[same(Cmd::Cut), same(Cmd::Copy), paste, same(Cmd::Rename), same(Cmd::Delete)]);
        }
        // Open. The double click action is in bold (Explorer).
        if Command::get(Cmd::Open).shown() {
            self.separator_for(1);
            let entry = self.command_item(Command::get(Cmd::Open)).bold().into();
            self.entries.push(entry);
        }
        // Folders: where they open. The classic submenu also lists the window's tab groups.
        match self.style {
            ContextMenuStyle::Classic => self.open_in_submenu(1),
            ContextMenuStyle::Modern => {
                let places = [
                    (Cmd::OpenInNewTab, tr_mark!("menu.word_tab")),
                    (Cmd::OpenInNewTabGroup, tr_mark!("menu.word_group")),
                    (Cmd::OpenInNewWindow, tr_mark!("menu.word_window")),
                ];
                let row = self.together(tr_mark!("menu.open_in"), &places);
                self.push_all(1, row);
            }
        }
        match open_with {
            Some(submenu) if Command::get(Cmd::OpenWith).shown() => self.push(1, submenu),
            _ => self.entry(1, Cmd::OpenWith),
        }
        self.entry(1, quick);
        self.entry(1, Cmd::OpenLinkTarget);
        // The views' commands on items (the FSN view's tree, the first-person view's inventory, the platformer's
        // backpack).
        self.view_entries(1, ContextSlot::Items);
        self.own_entries(1, OwnSlot::Open);
        // Clipboard and organize: lines in the classic menu; the modern one has them as its icons, and the path
        // and the name share a row.
        let copy_as = [(Cmd::CopyPath, tr_mark!("menu.word_path")), (Cmd::CopyName, tr_mark!("common.name"))];
        match self.style {
            ContextMenuStyle::Classic => {
                self.entry(2, Cmd::Cut);
                self.entry(2, Cmd::Copy);
                self.entry(2, Cmd::PasteIntoFolder);
                self.entry(2, Cmd::CopyPath);
                self.entry(3, Cmd::Rename);
                self.entry(3, Cmd::Delete);
            }
            ContextMenuStyle::Modern => {
                let row = self.together(tr_mark!("menu.copy_as"), &copy_as);
                self.push_all(3, row);
            }
        }
        // Duplicates of a compare view.
        if self.target.in_compare_view(self.cx) {
            self.entry(3, Cmd::ReplaceWithHardLinks);
        }
        let (copy, mv) = (tr_mark!("common.copy"), tr_mark!("menu.word_move"));
        let to_folder = self.together(tr_mark!("menu.to_folder"), &[(Cmd::CopyTo, copy), (Cmd::MoveTo, mv)]);
        self.push_all(3, to_folder);
        let halves = [(Cmd::CopyToOtherHalf, copy), (Cmd::MoveToOtherHalf, mv)];
        let to_other_half = self.together(tr_mark!("menu.to_other_half"), &halves);
        self.push_all(3, to_other_half);
        // Archive: an archive is unpacked here, anything else packed (packing an archive stands in "More").
        let archive = self.target.enabled(Cmd::ExtractHere, self.cx);
        self.entry(4, Cmd::ExtractHere);
        self.entry(4, Cmd::ExtractTo);
        if !archive {
            self.entry(4, Cmd::CompressToZip);
        }
        // In a compare view (left out elsewhere: nothing in it can run).
        self.submenu(4, Submenu::SelectDuplicates);
        // Marks. One favorite item offers its removal, anything else is added.
        let (selected, favorites) = self.target.favorites(self.cx);
        if selected == 1 && favorites == 1 {
            self.entry(5, Cmd::RemoveFromFavorites);
        } else {
            self.entry(5, Cmd::AddToFavorites);
        }
        self.own_entries(5, OwnSlot::Marks);
        self.folder_colors(5);
        let (tags, custom) = (self.target.tags_menu(self.cx), self.target.custom_commands(self.cx));
        self.push_some(5, tags);
        self.push_some(5, custom);
        self.own_entries(6, OwnSlot::Place);
        // The classic menu has "Copy path" among its lines, so only the name is left for "More".
        let mut copies = match self.style {
            ContextMenuStyle::Classic => vec![Cmd::CopyName],
            ContextMenuStyle::Modern => Vec::new(),
        };
        copies.extend([Cmd::AddToShelf, Cmd::CreateShortcut]);
        if archive {
            copies.push(Cmd::CompressToZip);
        }
        let mut tools = vec![other_quick, Cmd::CompareFiles];
        // A folder can become an rsync pair's local folder, and it or a drive can be read ahead with everything
        // below it.
        if self.target.single_local_folder(self.cx) {
            tools.extend([Cmd::NewSyncPair, Cmd::ScanFolder]);
        }
        let mut system = vec![Cmd::RunAsAdmin];
        if filemar_platform::ui_thread().native_menu().is_some() {
            system.push(Cmd::ShowMoreOptions);
        }
        let parts = vec![self.entries_of(&copies), self.entries_of(&tools), self.entries_of(&system)];
        self.more_submenu(6, parts);
        self.entry(6, Cmd::Properties);
    }

    /// The menu of items picked in the landscape's subfolders (not items of the shown folder): open them, show
    /// where they are, copy their paths.
    fn picked_menu(&mut self) {
        if Command::get(Cmd::Open).shown() {
            self.separator_for(0);
            let entry = self.command_item(Command::get(Cmd::Open)).bold().into();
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

    /// "Open in ▸" for the target's folders: new tab, new tab group, one of the window's groups, new window.
    fn open_in_submenu(&mut self, group: u8) {
        let places = self.target.open_folders(self.cx);
        let tabs = self.entries_of(&[Cmd::OpenInNewTab, Cmd::OpenInNewTabGroup]);
        let window = self.entries_of(&[Cmd::OpenInNewWindow]);
        let entity = self.target.entity().clone();
        let send: crate::tabs::menu::Send = std::rc::Rc::new(move |cmd, window, cx| {
            entity.update(cx, |root, cx| root.with_part(workspace::at, window, cx, |w, wcx| w.tab_cmd(cmd, wcx)))
        });
        let entry = crate::tabs::menu::folder_open_in_menu(self.target.read().tabs(), places, tabs, window, &send);
        self.push(group, entry);
    }

    /// The menu of the shown folder (a click on free space), in fixed groups like the item menu: view, open,
    /// clipboard, organize, comparing with the other list, marks with the custom commands, more and properties.
    fn background_menu(&mut self, open_with: Option<MenuEntry>) {
        let in_trash = self.target.in_trash(self.cx);
        self.view_submenu(0);
        self.submenu(0, Submenu::SortBy);
        self.submenu(0, Submenu::GroupBy);
        // The views' commands on their look (the calendar's date, left out in the other views: nothing in it can
        // run; the FSN view's unprune).
        self.view_entries(0, ContextSlot::Look);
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
        self.entry(2, Cmd::Paste);
        self.view_entries(2, ContextSlot::Paste);
        // The path and the name: the classic menu has the path here and the name in "More", the modern one both
        // as one row in "More".
        let copy_as = [(Cmd::CopyPath, tr_mark!("menu.word_path")), (Cmd::CopyName, tr_mark!("common.name"))];
        let names = match self.style {
            ContextMenuStyle::Classic => {
                self.entry(2, Cmd::CopyPath);
                self.entries_of(&[Cmd::CopyName])
            }
            ContextMenuStyle::Modern => self.together(tr_mark!("menu.copy_as"), &copy_as),
        };
        // New: a submenu in the classic menu, a row in the modern one.
        match self.style {
            ContextMenuStyle::Classic => {
                self.submenu_of(3, t("common.new"), |c| matches!(c.id, Cmd::NewFolder | Cmd::NewTextDocument))
            }
            ContextMenuStyle::Modern => {
                let kinds = [
                    (Cmd::NewFolder, tr_mark!("menu.word_folder")),
                    (Cmd::NewTextDocument, tr_mark!("menu.word_text_file")),
                ];
                let row = self.together(tr_mark!("common.new"), &kinds);
                self.push_all(3, row);
            }
        }
        self.entry(3, Cmd::SelectAll);
        self.submenu(3, Submenu::SelectDuplicates);
        // Inside an rsync pair's folder.
        if super::sync::shown_pair(self.target.read(), self.cx).is_some() {
            self.entry(3, Cmd::SyncNow);
        }
        // While comparing with the other list: what the comparison offers (turning it on and off stands in "More").
        self.entry(4, Cmd::SelectDifferences);
        let options = |c: &Command| c.submenu == Some(Submenu::Compare) && c.id != Cmd::CompareLists;
        self.submenu_of(4, t("cmd.compare_by"), options);
        self.entry(5, Cmd::ToggleFavorite);
        let custom = self.target.custom_commands(self.cx);
        self.push_some(5, custom);
        let (copy, mv) = (tr_mark!("common.copy"), tr_mark!("menu.word_move"));
        let mut shelf =
            self.together(tr_mark!("menu.shelf_here"), &[(Cmd::ShelfCopyHere, copy), (Cmd::ShelfMoveHere, mv)]);
        shelf.extend(names);
        let parts = vec![
            shelf,
            self.entries_of(&[Cmd::SaveFolderView, Cmd::ForgetFolderView]),
            // The shown folder with everything below it, read ahead.
            self.entries_of(&[Cmd::OpenInSystemFileManager, Cmd::ScanFolder]),
            self.entries_of(&[Cmd::CompareLists]),
        ];
        self.more_submenu(6, parts);
        self.entry(6, Cmd::Properties);
    }
}

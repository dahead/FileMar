//! What the item commands act on, and the one set of rules for them. An item command (rename, delete, cut, copy,
//! paste, copy path, folder color, favorites, open in a new tab or window, the system's menu, file manager,
//! terminal, Properties) acts on the active list's selection, or on a row of the navigation pane: from the row's
//! menu, or by its key while the pane has the keyboard ([`Root::run_on_row`]). Both go through `run_command`, so
//! a command does the same wherever it is started from, and its rules ([`item_rule`]) are asked for both.

use super::Root;
use crate::commands::Cmd;
use crate::list::FileList;
use crate::shared::Shared;
use crate::sidebar::{Row, SideAction};
use filemar_core::copy_path::{PathFormat, PathStyle, format_paths};
use filemar_core::places::Favorites as _;
use filemar_core::{remote, virtual_folder};
use gpui::{App, Context, Entity, Window};
use std::path::{Path, PathBuf};

/// What an item command acts on, for its rules. The list's facts are read only when a rule asks for them (most
/// are cached per selection; the few that collect paths are asked by one command each).
enum Source<'a> {
    List(&'a FileList),
    Row(&'a Row),
}

impl Source<'_> {
    /// The row stands for a real folder or file (not "This PC", the trash, a disconnected drive).
    fn real(row: &Row) -> bool {
        !virtual_folder::is_virtual(&row.path) && !row.dim
    }

    /// The command has items to act on.
    fn some(&self) -> bool {
        match self {
            Source::List(l) => l.has_selection(),
            Source::Row(r) => Self::real(r),
        }
    }

    /// How many of them are folders.
    fn folders(&self) -> usize {
        match self {
            Source::List(l) => l.selected_folders(),
            Source::Row(r) => usize::from(Self::real(r) && !r.file),
        }
    }

    /// Folders that open in a new tab: the selected ones (or the picked ones of a view), the row's folder.
    fn open_folders(&self) -> usize {
        match self {
            Source::List(l) => l.selected_folders() + l.picked_folders(),
            Source::Row(r) => usize::from(!r.file),
        }
    }

    /// The items may be moved and deleted.
    fn removable(&self) -> bool {
        match self {
            Source::List(l) => l.items_removable(),
            Source::Row(r) => super::side_rename::side_item_movable(r),
        }
    }

    /// The items may be renamed in place (books below the folder in the library are not).
    fn renamable(&self, root: &Root, cx: &App) -> bool {
        match self {
            Source::List(l) => l.items_editable() && l.deep_count() == 0,
            Source::Row(r) => root.side_can_rename(r, cx),
        }
    }

    /// The items are on this computer (not on a server, in an archive or a virtual folder).
    fn local(&self) -> bool {
        match self {
            Source::List(l) => l.has_local_items(),
            Source::Row(r) => Self::real(r) && !remote::is_remote(&r.path) && !crate::archive::in_archive(&r.path),
        }
    }

    /// The folder may take new items and the items may be marked (favorites).
    fn writable(&self) -> bool {
        match self {
            Source::List(l) => !l.is_read_only(),
            Source::Row(r) => Self::real(r) && !crate::archive::in_archive(&r.path),
        }
    }

    /// Paste lands here: the list's folder, the row's folder.
    fn takes_paste(&self) -> bool {
        match self {
            Source::List(l) => !l.is_read_only(),
            Source::Row(r) => !r.file && self.writable(),
        }
    }

    /// Paste into folder has its folder: the one selected folder of the list, the row's folder.
    fn paste_folder(&self, root: &Root, cx: &App) -> bool {
        match self {
            Source::List(l) => !l.is_read_only() && root.selected_single_folder(cx).is_some(),
            Source::Row(_) => self.takes_paste(),
        }
    }

    /// How many items there are and how many of them are favorites.
    fn favorites(&self, cx: &App) -> (usize, usize) {
        let shared = Shared::get(cx);
        let (s, case) = (&shared.settings, shared.platform.path_case());
        let favorite = |path: &Path| s.favorites.contains_path(&path.to_string_lossy(), case);
        match self {
            Source::List(l) => {
                let items = l.selected_items();
                (items.len(), items.iter().filter(|(path, _)| favorite(path)).count())
            }
            Source::Row(r) if Self::real(r) => (1, usize::from(favorite(&r.path))),
            Source::Row(_) => (0, 0),
        }
    }

    /// The items exist (the list always has its folder for Properties and Copy path).
    fn exists(&self) -> bool {
        match self {
            Source::List(_) => true,
            Source::Row(r) => Self::real(r),
        }
    }
}

/// The rules of the item commands, the same for the list's selection and a row of the pane (`None`: not one).
fn item_rule(cmd: Cmd, src: &Source, root: &Root, cx: &App) -> Option<bool> {
    let some = src.some();
    Some(match cmd {
        Cmd::Rename => some && src.renamable(root, cx),
        Cmd::Delete | Cmd::DeletePermanently | Cmd::Cut | Cmd::MoveTo => some && src.removable(),
        Cmd::Copy | Cmd::CopyTo => some,
        Cmd::Paste => src.takes_paste(),
        Cmd::PasteIntoFolder => src.paste_folder(root, cx),
        Cmd::CopyPath | Cmd::CopyName | Cmd::Properties => src.exists(),
        Cmd::FolderColor(_) => src.folders() > 0 && src.local(),
        // The system knows nothing of items on a server or in an archive.
        Cmd::OpenInSystemFileManager | Cmd::OpenInTerminal | Cmd::ShowMoreOptions => src.local(),
        Cmd::OpenInNewTab | Cmd::OpenInNewTabGroup => src.open_folders() > 0,
        // The selected folders, or the shown one while nothing is selected.
        Cmd::OpenInNewWindow => !some || src.folders() > 0,
        Cmd::AddToFavorites | Cmd::RemoveFromFavorites => {
            let (items, favorites) = src.favorites(cx);
            if cmd == Cmd::AddToFavorites { items > favorites && src.writable() } else { favorites > 0 }
        }
        _ => return None,
    })
}

/// The items an item command acts on when it runs.
pub(super) struct Picked {
    /// The items and whether each is a folder.
    pub items: Vec<(PathBuf, bool)>,
    /// The folder the command acts on when it needs one: the list's folder, the row's folder (a file's parent).
    pub folder: PathBuf,
}

impl Root {
    /// The pane's row an item command acts on while it runs from the pane.
    pub(super) fn pane_target(&self) -> Option<&Row> {
        self.chrome.pane_target.as_ref()
    }

    /// Runs `cmd` on the pane's `row` instead of the list's selection (the row's menu, its keys).
    pub(super) fn run_on_row(&mut self, cmd: Cmd, row: Row, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.chrome.pane_target.replace(row);
        self.run_command(cmd, window, cx);
        self.chrome.pane_target = before;
    }

    /// Whether `cmd` can run on the pane's `row` (the row's menu leaves out what cannot).
    pub(super) fn command_enabled_on_row(&self, cmd: Cmd, row: &Row, cx: &App) -> bool {
        self.row_command_enabled(cmd, row, cx).unwrap_or_else(|| self.command_enabled(cmd, cx))
    }

    /// The rules for a row of the pane: a tag or saved search is opened, renamed and deleted; a folder or file
    /// follows the item rules; every other item command does nothing there (`None`: not an item command).
    pub(super) fn row_command_enabled(&self, cmd: Cmd, row: &Row, cx: &App) -> Option<bool> {
        if cmd == Cmd::Open {
            return Some(true);
        }
        if row.tag.is_some() || row.saved_search {
            return match cmd {
                Cmd::Rename => Some(self.side_can_rename(row, cx)),
                Cmd::Delete => Some(true),
                _ => cmd.acts_on_items().then_some(false),
            };
        }
        item_rule(cmd, &Source::Row(row), self, cx).or_else(|| cmd.acts_on_items().then_some(false))
    }

    /// The item rules for the active list's selection.
    pub(super) fn list_item_rule(&self, cmd: Cmd, list: &FileList, cx: &App) -> Option<bool> {
        item_rule(cmd, &Source::List(list), self, cx)
    }

    /// The items an item command acts on now: the pane's row while it runs from there, else the list's selection.
    pub(super) fn picked(&self, cx: &App) -> Option<Picked> {
        if let Some(row) = self.pane_target() {
            let items = if Source::real(row) { vec![(row.path.clone(), !row.file)] } else { Vec::new() };
            let folder = if row.file {
                row.path.parent().map_or_else(|| row.path.clone(), Path::to_path_buf)
            } else {
                row.path.clone()
            };
            return Some(Picked { items, folder });
        }
        let list = self.active_list()?;
        let list = list.read(cx);
        Some(Picked { items: list.selected_items(), folder: list.folder().to_path_buf() })
    }

    /// The list item commands act on, `None` while they act on a row of the pane.
    pub(super) fn picked_list(&self) -> Option<Entity<FileList>> {
        if self.pane_target().is_some() { None } else { self.active_list() }
    }

    /// The folders that open in new tabs or windows: the row's folder, or the list's selected (or picked) ones.
    pub(super) fn picked_folders(&self, cx: &App) -> Vec<PathBuf> {
        match self.pane_target() {
            Some(row) if !row.file => vec![row.path.clone()],
            Some(_) => Vec::new(),
            None => self.active_list().map(|l| l.read(cx).selected_folder_paths()).unwrap_or_default(),
        }
    }

    /// How many items an item command acts on and how many of them are favorites.
    pub fn item_favorites(&self, cx: &App) -> (usize, usize) {
        match (self.pane_target(), self.active_list()) {
            (Some(row), _) => Source::Row(row).favorites(cx),
            (None, Some(list)) => Source::List(list.read(cx)).favorites(cx),
            (None, None) => (0, 0),
        }
    }

    /// Copy path / Copy name: the row's path, or the list's selection (its folder while nothing is selected).
    pub(super) fn copy_item_paths(&mut self, format: PathFormat, cx: &mut Context<Self>) {
        let text = match self.pane_target() {
            Some(row) => format_paths([row.path.to_string_lossy().as_ref()], format, PathStyle::native()),
            None => match self.active_list() {
                Some(list) => list.read(cx).selected_paths_as(format),
                None => return,
            },
        };
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
    }

    /// Open on a row: its folder is shown, its file opens with its application. False while the command acts on
    /// the list.
    pub(super) fn open_row(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(row) = self.pane_target() else { return false };
        let path = row.path.clone();
        let action = if row.file { SideAction::OpenFile(path) } else { SideAction::Go(path) };
        self.side_action(action, window, cx);
        true
    }

    /// Rename on a row: its name turns into a text field (Rename again selects the next part of the name). False
    /// while the command acts on the list.
    pub(super) fn rename_row(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(row) = self.pane_target().cloned() else { return false };
        if !self.next_side_name_part(cx) {
            self.start_side_rename(&row, window, cx);
        }
        true
    }

    /// Properties of the row (drives and network locations show their capacity and free space), or of the list's
    /// selection (the shown folder while nothing is selected).
    pub(super) fn item_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(row) = self.pane_target() {
            let volume = !row.sub
                && !remote::is_remote(&row.path)
                && (row.section == crate::sidebar::Section::Drives
                    || row.network.is_some()
                    || row.path.parent().is_none());
            let paths = vec![row.path.clone()];
            return self.open_properties(paths, volume, window, cx);
        }
        let Some(list) = self.active_list() else { return };
        let list = list.read(cx);
        let mut paths = list.selected_paths();
        // The items of This PC are drives.
        let volumes = !paths.is_empty() && virtual_folder::is_this_pc(list.folder());
        if paths.is_empty() {
            paths.push(list.folder().to_path_buf());
        }
        self.open_properties(paths, volumes, window, cx);
    }
}

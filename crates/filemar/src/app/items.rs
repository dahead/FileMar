//! What the item commands act on, and the one set of rules for them. An item command (rename, delete, cut, copy,
//! paste, copy path, folder color, favorites, open in a new tab or window, the system's menu, file manager,
//! terminal, Properties) acts on the active list's selection, or on a row of the navigation pane: from the row's
//! menu, or by its key while the pane has the keyboard (`WindowRequest::RunOnRow`). Both go through `run_command`, so
//! a command does the same wherever it is started from, and its rules ([`item_rule`]) are asked for both.

use super::part::WinRead;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{Cmd, Command};
use crate::list::{ListPane, ShownList};
use crate::sidebar::{Row, RowTarget};
use filemar_fs::listing::ItemKind;
use filemar_fs::path::{Item, ItemPath, Place};
use filemar_view::item_targets::{TargetSource, Targets};
use gpui::{App, Entity};
use std::path::Path;

/// What an item command acts on, for its rules. The list's facts are read only when a rule asks for them (most
/// are cached per selection; the few that collect paths are asked by one command each).
enum Source<'a> {
    List(ShownList<'a>),
    Row(&'a Row),
}

impl Source<'_> {
    /// The row stands for a real folder or file (not "This PC", the trash, a disconnected drive).
    fn real(row: &Row) -> bool {
        !row.state.dim && !row.is_virtual()
    }

    /// The command has items to act on.
    fn some(&self) -> bool {
        match self {
            Source::List(l) => l.has_targets(),
            Source::Row(r) => Self::real(r),
        }
    }

    /// How many of them are folders.
    fn folders(&self) -> usize {
        match self {
            Source::List(l) if l.has_view_targets() => l.targets().folder_count(),
            Source::List(l) => l.selection_summary().folders,
            Source::Row(r) => usize::from(Self::real(r) && !r.is_file()),
        }
    }

    /// Folders that open in a new tab: the targets' folders, the row's folder.
    fn open_folders(&self) -> usize {
        match self {
            Source::List(_) => self.folders(),
            Source::Row(r) => usize::from(r.place().is_some()),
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
    fn renamable(&self, row_renamable: &dyn Fn(&Row) -> bool) -> bool {
        match self {
            // What a view picked is not in the list's rows, where the field opens.
            Source::List(l) => l.items_editable() && l.deep_count() == 0 && !l.has_view_targets(),
            Source::Row(r) => row_renamable(r),
        }
    }

    /// The items are on this computer (not on a server, in an archive or a virtual folder).
    fn local(&self) -> bool {
        match self {
            Source::List(l) => l.place_is(Place::items_local),
            Source::Row(r) => {
                !r.state.dim
                    && match &r.target {
                        RowTarget::Place(place) => place.items_local(),
                        RowTarget::File(path) => path.is_local(),
                        RowTarget::Action(_) => false,
                    }
            }
        }
    }

    /// The folder may take new items and the items may be marked (favorites).
    fn writable(&self) -> bool {
        match self {
            Source::List(l) => l.place_is(Place::takes_items),
            Source::Row(r) => {
                !r.state.dim
                    && match &r.target {
                        RowTarget::Place(place) => place.takes_items(),
                        RowTarget::File(_) => true,
                        RowTarget::Action(_) => false,
                    }
            }
        }
    }

    /// Paste lands here: the list's folder, the row's folder.
    fn takes_paste(&self) -> bool {
        match self {
            Source::List(l) => l.place_is(Place::takes_items),
            Source::Row(r) => !r.is_file() && self.writable(),
        }
    }

    /// Paste into folder has its folder: the one selected folder of the list, the row's folder.
    fn paste_folder(&self) -> bool {
        match self {
            Source::List(l) => l.place_is(Place::takes_items) && super::clipboard::single_folder_of(l).is_some(),
            Source::Row(_) => self.takes_paste(),
        }
    }

    /// How many items there are and how many of them are favorites.
    fn favorites(&self, cx: &App) -> (usize, usize) {
        let settings = SettingsStore::read(cx);
        let (s, case) = (&settings, filemar_platform::current().path_case());
        let favorite = |path: &Path, kind: ItemKind| {
            crate::archive::favorite_target(path, kind).is_some_and(|t| s.navigation.favorites.contains(&t, case))
        };
        match self {
            Source::List(l) => {
                let targets = l.targets();
                (targets.len(), targets.items.iter().filter(|t| favorite(&t.path, t.kind)).count())
            }
            Source::Row(r) if Self::real(r) => {
                let favorite = r.favorite().is_some_and(|t| s.navigation.favorites.contains(&t, case));
                (1, usize::from(favorite))
            }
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

/// The rules of the item commands, the same for the list's selection and a row of the pane (`None`: not one);
/// `row_renamable` tells whether a row may be renamed.
fn item_rule(cmd: Cmd, src: &Source, row_renamable: &dyn Fn(&Row) -> bool, cx: &App) -> Option<bool> {
    let some = src.some();
    Some(match cmd {
        Cmd::Rename => some && src.renamable(row_renamable),
        Cmd::Delete | Cmd::DeletePermanently | Cmd::Cut | Cmd::MoveTo => some && src.removable(),
        Cmd::Copy | Cmd::CopyTo => some,
        Cmd::Paste => src.takes_paste(),
        Cmd::PasteIntoFolder => src.paste_folder(),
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

/// The item rules for a list's selection.
pub(super) fn list_item_rule(cmd: Cmd, list: ShownList<'_>, cx: &App) -> Option<bool> {
    item_rule(cmd, &Source::List(list), &|_| false, cx)
}

/// The items an item command acts on: the pane's `row` while it runs from the pane, else the `list`'s targets (its
/// selection, or what its view picked).
pub(super) fn targets(row: Option<&Row>, list: Option<Entity<ListPane>>, cx: &App) -> Option<Targets> {
    if let Some(row) = row {
        // The targets name their items by path: the row's place or file is written as one here.
        let path = row.command_path().unwrap_or_default();
        let (folder, kind) = match &row.target {
            RowTarget::File(file) => {
                (file.parent().map_or_else(|| path.clone(), ItemPath::into_path_buf), ItemKind::File)
            }
            RowTarget::Place(_) | RowTarget::Action(_) => (path.clone(), ItemKind::Folder),
        };
        let items = if Source::real(row) { vec![Item::new(path, kind)] } else { Vec::new() };
        return Some(Targets { items, folder, source: TargetSource::Row });
    }
    Some(list?.read(cx).shown(cx).targets())
}

/// The folders that open in new tabs or windows: the pane's `row` when it is a folder, else the `list`'s target
/// folders.
pub(super) fn target_folders(row: Option<&Row>, list: Option<Entity<ListPane>>, cx: &App) -> Vec<Place> {
    match row {
        Some(row) => row.place().cloned().into_iter().collect(),
        None => {
            // The list hands out its selected folders as paths: their places are read here, once.
            let paths = list.map(|p| p.read(cx).shown(cx).selected_folder_paths()).unwrap_or_default();
            paths.iter().filter_map(|p| crate::archive::place_of(p)).collect()
        }
    }
}

/// The rules for a row of the pane: a tag or saved search is opened, renamed and deleted; a folder or file follows
/// the item rules; every other item command does nothing there (`None`: not an item command).
pub(super) fn row_rule(cmd: Cmd, row: &Row, cx: &App) -> Option<bool> {
    if cmd == Cmd::Open {
        return Some(true);
    }
    if row.tag.is_some() || row.saved_search {
        return match cmd {
            Cmd::Rename => Some(super::side_rename::can_rename(row, cx)),
            Cmd::Delete => Some(true),
            _ => Command::get(cmd).acts_on_items().then_some(false),
        };
    }
    item_rule(cmd, &Source::Row(row), &|r| super::side_rename::can_rename(r, cx), cx)
        .or_else(|| Command::get(cmd).acts_on_items().then_some(false))
}

/// How many items an item command acts on (the pane's row while it runs from the pane, else the active list's
/// selection) and how many of them are favorites.
pub(super) fn item_favorites(read: WinRead<'_>, cx: &App) -> (usize, usize) {
    match (read.pane_row(), read.active_pane()) {
        (Some(row), _) => Source::Row(row).favorites(cx),
        (None, Some(pane)) => Source::List(pane.read(cx).shown(cx)).favorites(cx),
        (None, None) => (0, 0),
    }
}

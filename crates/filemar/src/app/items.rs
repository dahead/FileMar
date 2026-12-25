//! What the item commands act on, and the one set of rules for them. An item command (rename, delete, cut, copy,
//! paste, copy path, folder color, favorites, open in a new tab or window, the system's menu, file manager,
//! terminal, Properties) acts on the active list's selection, or on a row of the navigation pane: from the row's
//! menu, or by its key while the pane has the keyboard (`WindowRequest::RunOnRow`). Both go through `run_command`, so
//! a command does the same wherever it is started from, and its rules ([`item_rule`]) are asked for both.

use super::external::TransferSources;
use super::part::WinRead;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{Cmd, Command};
use crate::list::{ListPane, ShownList};
use crate::sidebar::{Row, RowKind};
use filemar_fs::listing::ItemKind;
use filemar_fs::path::{Item, ItemAccess, Place};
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
            Source::List(l) => l.items_place().is_some_and(|p| p.items_removable()),
            Source::Row(r) => super::side_rename::side_item_movable(r),
        }
    }

    /// The items may be renamed in place (books below the folder in the library are not).
    fn renamable(&self, row_renamable: &dyn Fn(&Row) -> bool) -> bool {
        match self {
            // What a view picked is not in the list's rows, where the field opens: only a view with a place for the
            // field renames it.
            Source::List(l) => {
                l.items_place().is_some_and(|p| p.items_renamable())
                    && l.deep_count() == 0
                    && (!l.has_view_targets() || l.renames_pick())
            }
            Source::Row(r) => row_renamable(r),
        }
    }

    /// The items are on this computer (not on a server, in an archive or a virtual folder).
    fn local(&self) -> bool {
        match self {
            Source::List(l) => l.items_place().is_some_and(|p| p.items_local()),
            Source::Row(r) => !r.state.dim && r.items_local(),
        }
    }

    /// The folder may take new items and the items may be marked (favorites).
    fn writable(&self) -> bool {
        match self {
            Source::List(l) => l.items_place().is_some_and(|p| p.takes_items()),
            Source::Row(r) => !r.state.dim && r.takes_items(),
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
            Source::List(l) => self.writable() && super::clipboard::single_folder_of(l).is_some(),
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
/// `row_renamable` tells whether a row may be renamed, `read` what the window holds besides (the other half).
fn item_rule(
    cmd: Cmd,
    src: &Source,
    row_renamable: &dyn Fn(&Row) -> bool,
    read: WinRead<'_>,
    cx: &App,
) -> Option<bool> {
    let some = src.some();
    let other_half = || read.other_half_folder().is_some();
    Some(match cmd {
        Cmd::Rename => some && src.renamable(row_renamable),
        Cmd::Delete | Cmd::DeletePermanently | Cmd::Cut | Cmd::MoveTo => some && src.removable(),
        Cmd::Copy | Cmd::CopyTo => some,
        Cmd::CopyToOtherHalf => some && other_half(),
        Cmd::MoveToOtherHalf => some && src.removable() && other_half(),
        Cmd::Paste => src.takes_paste(),
        Cmd::PasteIntoFolder => src.paste_folder(),
        Cmd::CopyPath | Cmd::CopyName | Cmd::Properties => src.exists(),
        Cmd::FolderColor(_) | Cmd::PickFolderColor => src.folders() > 0 && src.local(),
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
pub(super) fn list_item_rule(cmd: Cmd, list: ShownList<'_>, read: WinRead<'_>, cx: &App) -> Option<bool> {
    item_rule(cmd, &Source::List(list), &|_| false, read, cx)
}

/// The items an item command acts on: the pane's `row` while it runs from the pane, else the `list`'s targets (its
/// selection, or what its view picked).
pub(super) fn targets(row: Option<&Row>, list: Option<Entity<ListPane>>, cx: &App) -> Option<Targets> {
    if let Some(row) = row {
        // The targets name their items by path: the row's place or file is written as one here.
        let path = row.command_path().unwrap_or_default();
        let (folder, kind) = match &row.kind {
            RowKind::File(file) => (file.parent().map(Place::from), ItemKind::File),
            _ => (row.place(), ItemKind::Folder),
        };
        let items = if Source::real(row) { vec![Item::new(path, kind)] } else { Vec::new() };
        return Some(Targets { items, folder, source: TargetSource::Row });
    }
    Some(list?.read(cx).shown(cx).targets())
}

/// What a transfer command (Copy to, Move to, to the other half) takes: the pane's `row` while it runs from the
/// pane, else the `list`'s targets, with what the transfer may do with them where they lie.
pub(super) fn transfer_sources(row: Option<&Row>, list: Option<Entity<ListPane>>, cx: &App) -> Option<TransferSources> {
    if row.is_some() {
        let targets = targets(row, None, cx)?;
        let access = targets.folder.as_ref().map_or(ItemAccess::ReadOnly, Place::item_access);
        return Some(TransferSources { items: crate::archive::item_locations(&targets.items), access });
    }
    let list = list?;
    let list = list.read(cx).shown(cx);
    // A compare view's items are real files: moved like any others.
    let access = list.items_place().map_or(ItemAccess::ReadOnly, |place| place.item_access());
    Some(TransferSources { items: crate::archive::item_locations(&list.targets().items), access })
}

/// The folders that open in new tabs or windows: the pane's `row` when it is a folder, else the `list`'s target
/// folders.
pub(super) fn target_folders(row: Option<&Row>, list: Option<Entity<ListPane>>, cx: &App) -> Vec<Place> {
    match row {
        Some(row) => row.place().into_iter().collect(),
        None => {
            // The list hands out its selected folders as paths: their places are read here, once.
            let paths = list.map(|p| p.read(cx).shown(cx).selected_folder_paths()).unwrap_or_default();
            paths.iter().filter_map(|p| crate::archive::place_of(p)).collect()
        }
    }
}

/// The rules for a row of the pane: a tag or saved search is opened, renamed and deleted; a folder or file follows
/// the item rules; every other item command does nothing there (`None`: not an item command).
pub(super) fn row_rule(cmd: Cmd, row: &Row, read: WinRead<'_>, cx: &App) -> Option<bool> {
    if cmd == Cmd::Open {
        return Some(true);
    }
    if row.tag().is_some() || row.saved_search().is_some() {
        return match cmd {
            Cmd::Rename => Some(super::side_rename::can_rename(row, cx)),
            Cmd::Delete => Some(true),
            _ => Command::get(cmd).acts_on_items().then_some(false),
        };
    }
    item_rule(cmd, &Source::Row(row), &|r| super::side_rename::can_rename(r, cx), read, cx)
        .or_else(|| Command::get(cmd).acts_on_items().then_some(false))
}

/// How many items an item command acts on (the pane's `row` while it runs from the pane, else the `list`'s
/// selection) and how many of them are favorites.
pub(super) fn item_favorites(row: Option<&Row>, list: Option<Entity<ListPane>>, cx: &App) -> (usize, usize) {
    match (row, list) {
        (Some(row), _) => Source::Row(row).favorites(cx),
        (None, Some(pane)) => Source::List(pane.read(cx).shown(cx)).favorites(cx),
        (None, None) => (0, 0),
    }
}

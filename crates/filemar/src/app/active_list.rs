//! The window part over the active tab's list (`Owner::List`): the list and view commands, the list settings every
//! list follows, the item commands that only read what they act on (Copy path, Copy name, the favorites,
//! Properties) and the item dialogs (Properties, Disk usage, Rename multiple, Select by pattern) with the choices they
//! remember per window. What it acts on is the active list ([`WinRead::active_list`]) or, for an item command started
//! from the navigation pane, the pane's row ([`WinRead::pane_row`]).

use super::active_list;
use super::dialog::{Ask, Kind};
use super::file_ops;
use super::part::{CommandTarget, WinCx, WinRead, WindowRequest};
use super::workspace;
use crate::app::views::registry;
use crate::app_state::settings_store::SettingsStore;
use crate::archive::item_location;
use crate::commands::Cmd;
use crate::dialogs::batch_rename::{BatchRename, RenameOutcome};
use crate::dialogs::disk_usage::{DiskUsage, UsageAction};
use crate::dialogs::pattern_select::{PatternEvent, PatternSelect};
use crate::dialogs::properties::PropertiesOf;
use crate::dialogs::{DialogEvent, Properties};
use crate::list::{FileList, FolderViewState, ListPane};
use filemar_core::copy_path::{PathFormat, format_paths};
use filemar_core::navigation::{Favorite, FavoriteTarget};
use filemar_fs::listing::{GroupBy, SortOrder};
use filemar_fs::path::{LocalPath, Place};
use filemar_fs::rename::{RenameOptions, RenameResult};
use filemar_ui_base::notice::Notice;
use filemar_view::view_cmd::CmdKind;
use gpui::{App, AppContext as _, Context, Entity};
use std::path::Path;

/// The choices the item dialogs remember per window.
#[derive(Default)]
pub(super) struct ActiveList {
    /// Batch rename starts with the options used last.
    rename_options: RenameOptions,
    /// The pattern of the last "Select by pattern".
    pattern: String,
}

impl ActiveList {
    /// Properties of `of` (the selected items, or the shown folder when nothing is selected; drives show their
    /// capacity and free space instead of counting their files).
    fn open_properties(of: PropertiesOf, wcx: &mut WinCx<'_, '_>) {
        // A virtual place (This PC, the trash, a tag view) has no properties.
        if of.is_empty() {
            return;
        }
        let algorithm = SettingsStore::read(wcx.cx).tools.hash_algorithm;
        let dialog = wcx.cx.new(|cx| Properties::new(of, algorithm, cx));
        let close =
            |_: &mut ActiveList, _: &DialogEvent, wcx: &mut WinCx<'_, '_>| wcx.request(WindowRequest::CloseDialog);
        let ask = Ask::new(dialog, Kind::Other, true, |_| Some(DialogEvent::Close), active_list::at, close);
        wcx.request(WindowRequest::Dialog(ask));
    }

    /// Properties of the pane's row (drives and network locations show their capacity and free space), or of the
    /// list's selection (the shown folder while nothing is selected).
    fn item_properties(wcx: &mut WinCx<'_, '_>) {
        if let Some(row) = wcx.read.pane_row() {
            let root = row.local_folder().is_some_and(|folder| folder.parent().is_none());
            let volume = !row.is_sub()
                && row.place().is_some_and(|place| !place.is_remote())
                && (row.section == crate::sidebar::Section::Drives || row.state.network.is_some() || root);
            let of = match row.local_folder().filter(|_| volume) {
                Some(folder) => PropertiesOf::Volumes(vec![folder.clone()]),
                None => PropertiesOf::Items(row.command_path().iter().filter_map(|p| item_location(p)).collect()),
            };
            return Self::open_properties(of, wcx);
        }
        let Some(pane) = wcx.read.active_pane() else { return };
        let list = pane.read(wcx.cx).shown(wcx.cx);
        let items: Vec<_> = list.targets().paths().iter().filter_map(|p| item_location(p)).collect();
        let of = if items.is_empty() {
            PropertiesOf::Items(item_location(list.folder()).into_iter().collect())
        } else if matches!(list.place(), Some(Place::ThisPc)) {
            // The items of This PC are drives.
            PropertiesOf::Volumes(items.iter().filter_map(|item| item.local().cloned()).collect())
        } else {
            PropertiesOf::Items(items)
        };
        Self::open_properties(of, wcx);
    }

    /// F2 with several items, or Edit → Rename multiple: batch rename of the active list's selection.
    fn batch_rename_selected(&mut self, wcx: &mut WinCx<'_, '_>) {
        let Some(list) = wcx.read.active_list() else { return };
        if !list.read(wcx.cx).items_editable() {
            return;
        }
        let Some((folder, sources, existing)) = list.read(wcx.cx).rename_sources() else {
            let text = filemar_i18n::t("app.items_several_folders_cannot").to_string();
            list.update(wcx.cx, |l, cx| l.show_message(Notice::error(text), cx));
            return;
        };
        let options = self.rename_options.clone();
        let window = &mut *wcx.window;
        let dialog = wcx.cx.new(|cx| BatchRename::new(folder, sources, existing, options, window, cx));
        let answer = |part: &mut ActiveList, e: &RenameOutcome, wcx: &mut WinCx<'_, '_>| {
            if let RenameOutcome::Done { folder, result, options } = e {
                part.rename_options = options.clone();
                renamed(folder, result, wcx);
            }
            wcx.request(WindowRequest::CloseDialog);
        };
        let cancel = |d: &BatchRename| (!d.running()).then_some(RenameOutcome::Cancelled);
        let ask = Ask::new(dialog, Kind::Other, false, cancel, active_list::at, answer);
        wcx.request(WindowRequest::Dialog(ask));
    }

    /// Disk usage of `folder`; "Show in list" opens the zoomed folder in the active tab.
    fn open_disk_usage(folder: LocalPath, wcx: &mut WinCx<'_, '_>) {
        let dialog = wcx.cx.new(|cx| DiskUsage::new(folder, cx));
        let answer = |_: &mut ActiveList, e: &UsageAction, wcx: &mut WinCx<'_, '_>| {
            if let (UsageAction::Go(path), Some(pane)) = (e, wcx.read.active_pane())
                && let Some(place) = crate::archive::place_of(path)
            {
                pane.update(wcx.cx, |p, cx| p.navigate(place, cx));
            }
            wcx.request(WindowRequest::CloseDialog);
        };
        let ask = Ask::new(dialog, Kind::Other, true, |_| Some(UsageAction::Close), active_list::at, answer);
        wcx.request(WindowRequest::Dialog(ask));
    }

    /// Edit → Select by pattern (select or deselect) for the active list; the status bar shows the new selection.
    fn open_pattern_select(&mut self, wcx: &mut WinCx<'_, '_>) {
        let Some(list) = wcx.read.active_list() else { return };
        let last = self.pattern.clone();
        let window = &mut *wcx.window;
        let dialog = wcx.cx.new(|cx| PatternSelect::new(list, &last, window, cx));
        let answer = |part: &mut ActiveList, e: &PatternEvent, wcx: &mut WinCx<'_, '_>| {
            wcx.request(WindowRequest::CloseDialog);
            let PatternEvent::Apply { patterns, action } = e else { return };
            patterns.text().clone_into(&mut part.pattern);
            let Some(list) = wcx.read.active_list() else { return };
            // The status bar shows the new selection count.
            list.update(wcx.cx, |l, cx| l.select_by_pattern(patterns, *action, cx));
        };
        let ask = Ask::new(dialog, Kind::Other, true, |_| Some(PatternEvent::Cancel), active_list::at, answer);
        wcx.request(WindowRequest::Dialog(ask));
    }

    /// Copy path / Copy name: the pane's row's path, or the list's selection (its folder while nothing is selected).
    fn copy_item_paths(format: PathFormat, wcx: &mut WinCx<'_, '_>) {
        let text = match wcx.read.pane_row() {
            Some(row) => match row.command_path() {
                Some(path) => format_paths([path.as_path()], format),
                // A row that mounts or connects something has no path yet.
                None => return,
            },
            None => match wcx.read.active_pane() {
                Some(pane) => pane.read(wcx.cx).shown(wcx.cx).target_paths_as(format),
                None => return,
            },
        };
        wcx.cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
    }

    /// Adds the files and folders an item command acts on to the favorites (`add`) or removes them.
    fn favorite_selection(add: bool, wcx: &mut WinCx<'_, '_>) {
        let Some(targets) = wcx.read.targets(wcx.cx) else { return };
        SettingsStore::change(wcx.cx, |s| {
            let case = filemar_platform::current().path_case();
            for target in &targets.items {
                let Some(favorite) = crate::archive::favorite_target(&target.path, target.kind) else { continue };
                let list = &mut s.navigation.favorites;
                if add {
                    list.add(Favorite::new(favorite), case);
                } else {
                    list.remove(&favorite, case);
                }
            }
        });
    }
}

/// After a batch rename: the renames go on the undo stack, the list reads the folder again and the status bar says
/// what happened.
fn renamed(folder: &Path, result: &RenameResult, wcx: &mut WinCx<'_, '_>) {
    // Undo works on this computer's files only.
    if !result.done.is_empty()
        && let Some(folder) = crate::archive::local_path(folder)
    {
        let entry = filemar_core::undo::UndoEntry::Rename { folder, renames: result.done.clone() };
        wcx.later(file_ops::at, move |t, wcx| t.record_undo(entry, wcx));
    }
    let notice = match result.errors.first() {
        Some(e) => {
            let name = e.path.as_deref().and_then(std::path::Path::file_name).unwrap_or_default().to_string_lossy();
            let n = result.errors.len();
            Notice::error(filemar_i18n::tn!("app.not_renamed", n, n, name, e.cause))
        }
        None => Notice::info(filemar_i18n::tn!("app.items_renamed", result.done.len())),
    };
    if let Some(list) = wcx.read.active_list() {
        list.update(wcx.cx, |l, cx| {
            l.refresh(cx);
            l.show_message(notice, cx);
        });
    }
}

impl CommandTarget for ActiveList {
    fn run(&mut self, cmd: Cmd, wcx: &mut WinCx<'_, '_>) {
        let pane = wcx.read.active_pane();
        match cmd {
            Cmd::OpenInNewTab if wcx.read.pane_row().is_some() => {
                for folder in wcx.read.target_folders(wcx.cx) {
                    wcx.later(workspace::at, move |w, wcx| w.open_in_new_tab(folder, wcx));
                }
            }
            Cmd::CopyPath => Self::copy_item_paths(PathFormat::Full, wcx),
            Cmd::CopyName => Self::copy_item_paths(PathFormat::Name, wcx),
            Cmd::AddToFavorites | Cmd::RemoveFromFavorites => Self::favorite_selection(cmd == Cmd::AddToFavorites, wcx),
            Cmd::ToggleFavorite => {
                let target = FavoriteTarget::Folder(wcx.read.tabs().strip().active_tab().place().clone());
                SettingsStore::change(wcx.cx, |s| {
                    let case = filemar_platform::current().path_case();
                    if !s.navigation.favorites.remove(&target, case) {
                        s.navigation.favorites.add(Favorite::new(target), case);
                    }
                });
            }
            // For the active tab, kept while it browses (details views regroup).
            Cmd::GroupBy(by) => {
                if let Some(pane) = pane {
                    pane.update(wcx.cx, |p, cx| p.set_group_by(by, cx));
                }
            }
            Cmd::Properties => Self::item_properties(wcx),
            // A single selected folder, else the shown one.
            Cmd::DiskUsage => {
                if let Some(pane) = pane {
                    let list = pane.read(wcx.cx).shown(wcx.cx);
                    let items = list.targets().items;
                    let folder = match items.as_slice() {
                        [one] if one.is_folder() => crate::archive::local_path(&one.path),
                        _ => list.place().and_then(Place::local_folder).cloned(),
                    };
                    // Only a folder on this computer is scanned.
                    if let Some(folder) = folder {
                        Self::open_disk_usage(folder, wcx);
                    }
                }
            }
            Cmd::RenameMultiple => self.batch_rename_selected(wcx),
            Cmd::SelectByPattern => self.open_pattern_select(wcx),
            Cmd::Rename if pane.as_ref().is_some_and(|p| p.read(wcx.cx).list().read(wcx.cx).selected_count() > 1) => {
                self.batch_rename_selected(wcx);
            }
            _ => run_list_command(cmd, pane, wcx.cx),
        }
    }

    fn enabled(&self, cmd: Cmd, read: WinRead<'_>, cx: &App) -> Option<bool> {
        list_command_enabled(cmd, read, cx)
    }

    fn checked(&self, cmd: Cmd, read: WinRead<'_>, cx: &App) -> Option<bool> {
        let s = SettingsStore::read(cx);
        let list = read.active_list();
        match cmd {
            Cmd::FolderPlacement(placement) => Some(s.list.folder_placement == placement),
            // A toggle or choice of a view: off while another view is shown.
            Cmd::ForView(vc) if registry().command(vc).is_some_and(|c| matches!(c.kind, CmdKind::Check)) => {
                read.active_pane().map(|p| p.read(cx).shown(cx).view_checked(vc).unwrap_or(false))
            }
            Cmd::SortBy(key) => Some(sort_of(list.as_ref(), cx).key == key),
            Cmd::SortDirection(direction) => Some(sort_of(list.as_ref(), cx).direction == direction),
            Cmd::GroupBy(by) => Some(group_by_of(list.as_ref(), cx) == by),
            Cmd::View(mode) => list.map(|l| l.read(cx).mode() == mode),
            Cmd::CompareMode(mode) => Some(s.search.compare.mode == mode),
            Cmd::ToggleFavorite => {
                let place = read.tabs().strip().active_tab().place().clone();
                let case = filemar_platform::current().path_case();
                Some(s.navigation.favorites.contains(&FavoriteTarget::Folder(place), case))
            }
            _ => None,
        }
    }
}

/// Commands acting on the file list of the active tab (and list settings shared by all lists).
fn run_list_command(cmd: Cmd, pane: Option<Entity<ListPane>>, cx: &mut App) {
    match cmd {
        Cmd::SizeColumnsToFit => {
            if let Some(pane) = pane {
                pane.update(cx, |p, cx| p.size_columns_to_fit(cx));
            }
        }
        // Every list sorts again before the next frame (`FileList::sync_settings`).
        Cmd::FolderPlacement(placement) => SettingsStore::change(cx, |s| {
            s.list.folder_placement = placement;
        }),
        // Comparing again with the new options happens before the next frame (`sync_compare`).
        Cmd::CompareMode(mode) => SettingsStore::change(cx, |s| {
            s.search.compare.mode = mode;
        }),
        Cmd::SortBy(_) | Cmd::SortDirection(_) => {
            let mut sort = sort_of(pane.as_ref().map(|p| p.read(cx).list()), cx);
            match cmd {
                Cmd::SortBy(key) if sort.key != key => {
                    sort.key = key;
                    sort.direction = key.start_direction();
                }
                Cmd::SortDirection(direction) => sort.direction = direction,
                _ => {}
            }
            // For the active tab (kept while it browses).
            if let Some(pane) = pane {
                pane.update(cx, |p, cx| p.sort_by_user(sort, cx));
            }
        }
        _ => {
            let Some(pane) = pane else { return };
            pane.update(cx, |p, cx| list_command(p, cmd, cx));
        }
    }
}

/// The sort order of `list` (the default sort order without one).
pub(super) fn sort_of(list: Option<&Entity<FileList>>, cx: &App) -> SortOrder {
    match list {
        Some(list) => list.read(cx).sort(),
        None => SettingsStore::read(cx).list.sort,
    }
}

/// "Group by" of `list` (the default grouping without one).
pub(super) fn group_by_of(list: Option<&Entity<FileList>>, cx: &App) -> GroupBy {
    match list {
        Some(list) => list.read(cx).group_by(),
        None => SettingsStore::read(cx).list.group_by,
    }
}

/// Whether a list command can run now (`None`: not a list command, or no list is shown). The one place for the
/// rules of the item and folder commands: menus, toolbars, palette, keyboard and running them all ask here.
fn list_command_enabled(cmd: Cmd, read: WinRead<'_>, cx: &App) -> Option<bool> {
    let pane = read.active_pane()?;
    let l = pane.read(cx).shown(cx);
    let ro = !l.place_is(Place::takes_items);
    // On a server: no tools that need the files on this computer.
    let local = l.place_is(Place::items_local);
    // A view's own commands are off while another view is shown.
    if let Some(vc) = cmd.view_cmd() {
        return Some(l.view_command_state(vc).unwrap_or(false));
    }
    Some(match cmd {
        Cmd::RenameMultiple => l.selected_count() > 1 && (local || l.in_saved_search()) && l.deep_count() == 0,
        Cmd::NewFolder | Cmd::NewTextDocument => !ro,
        Cmd::DiskUsage => local,
        // Gray while every column already has its auto width.
        Cmd::SizeColumnsToFit => l.shows_columns() && l.has_column_widths(),
        Cmd::CalculateFolderSizes => local && l.shows_folders(),
        Cmd::SelectNone => l.has_selection(),
        // Groups are drawn by the details view only; a zoom step at the end of the range changes nothing.
        Cmd::GroupBy(_) => l.shows_columns(),
        Cmd::Zoom(step) => l.can_zoom(step),
        Cmd::Open => l.has_targets(),
        Cmd::SelectDuplicates(_) => l.has_duplicate_groups(),
        Cmd::SelectDifferences | Cmd::GoToDifference(_) | Cmd::SortBy(filemar_fs::listing::SortKey::Compare) => {
            l.is_comparing()
        }
        Cmd::OpenFileLocation => l.can_open_location(),
        Cmd::OpenLinkTarget => l.selected_link(),
        // Saving again only when the list shows another look than the saved one.
        Cmd::SaveFolderView => matches!(l.folder_view_state(), FolderViewState::Unsaved | FolderViewState::Changed),
        Cmd::ForgetFolderView => matches!(l.folder_view_state(), FolderViewState::Saved | FolderViewState::Changed),
        _ => return None,
    })
}

/// A list command through the pane: what may reach the views by the pane's door, the rest on the list.
fn list_command(p: &mut ListPane, cmd: Cmd, cx: &mut Context<ListPane>) {
    match cmd {
        Cmd::Open => p.open_selected(cx),
        Cmd::OpenInNewTab => p.open_selected_in_new_tabs(cx),
        Cmd::OpenFileLocation => p.open_file_location(cx),
        Cmd::OpenInTerminal => p.shown(cx).open_terminal(),
        Cmd::CreateShortcut => p.create_shortcuts(cx),
        Cmd::View(mode) => p.set_mode(mode, cx),
        Cmd::Zoom(step) => p.zoom(step, cx),
        _ if let Some(vc) = cmd.view_cmd() => {
            p.view_command(vc, cx);
        }
        Cmd::ParentFolder => p.go_up(cx),
        _ => {
            p.list().update(cx, |l, cx| model_command(l, cmd, cx));
            return;
        }
    }
    p.list().update(cx, |_, cx| cx.notify());
}

/// A list command that touches only the model.
fn model_command(l: &mut FileList, cmd: Cmd, cx: &mut Context<FileList>) {
    match cmd {
        Cmd::OpenLinkTarget => l.open_link_target(),
        Cmd::Refresh => l.refresh(cx),
        Cmd::SelectAll => l.select_all(cx),
        Cmd::SelectNone => l.select_none(cx),
        Cmd::InvertSelection => l.invert_selection(cx),
        Cmd::SelectDifferences => l.select_differences(cx),
        Cmd::SelectDuplicates(rule) => l.select_duplicates(rule, cx),
        Cmd::GoToDifference(step) => l.go_to_difference(step, cx),
        Cmd::Rename if l.is_renaming() => l.next_rename_part(cx),
        Cmd::Rename if l.selected_count() <= 1 => l.begin_rename(cx),
        Cmd::NewFolder => l.create_new(true),
        Cmd::NewTextDocument => l.create_new(false),
        Cmd::CalculateFolderSizes => l.calculate_folder_sizes(cx),
        Cmd::SaveFolderView => l.save_folder_view(cx),
        Cmd::ForgetFolderView => l.forget_folder_view(cx),
        _ => return,
    }
    cx.notify();
}

pub(super) use super::actions::list_at as at;

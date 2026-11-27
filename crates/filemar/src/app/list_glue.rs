//! The window's side of the file list: the list's events the window handles (column menu, new tabs, recent files,
//! …) and the commands that act on the active tab's list, with their enabled and checked state.

use super::Root;
use crate::commands::{Cmd, NO_FOLDER_COLOR};
use crate::list::{FileList, FolderViewState, ListEvent};
use crate::shared::Shared;
use filemar_core::copy_path::PathFormat;
use filemar_core::folder_colors::PALETTE;
use filemar_core::listing::sort::SortOrder;
use filemar_core::places::{Favorite, Favorites as _};
use gpui::{AppContext as _, BorrowAppContext as _, Context, Entity, Window};

impl Root {
    /// List events that are not about navigation (those are in `Root::list_event`).
    pub(super) fn list_glue_event(
        &mut self,
        list: Entity<FileList>,
        event: &ListEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ListEvent::ColumnMenu(at) => {
                let mut entries = FileList::column_menu_entries(&list, cx);
                entries.push(crate::widgets::menu::MenuEntry::Separator);
                entries.push(self.command_entry(Cmd::SizeColumnsToFit, window, cx));
                self.open_menu(entries, *at, window, cx);
            }
            ListEvent::SearchInNewTab { scope, recursive, query } => {
                let (folder, group) = (list.read(cx).folder().to_path_buf(), self.tabs.active_tab().group.clone());
                let index = self.tabs.open(folder, None, group, true);
                self.activate_tab(index, window, cx);
                if let Some(list) = self.tabs.active_list().cloned() {
                    list.update(cx, |l, cx| l.search_here(*scope, *recursive, query, cx));
                }
                // Typing goes on in the search box, now for the new tab.
                crate::widgets::TextInput::focus(&self.find.input, window, cx);
            }
            ListEvent::OpenInNewTab(path) => {
                // Like a browser's middle click: the new tab opens behind the current one, browsing on in the look
                // of this list.
                let index = self.tabs.open(path.clone(), None, None, false);
                self.tabs.tabs[index].saved.look = Some(list.read(cx).own_look());
            }
            ListEvent::Opened(files) => {
                cx.update_global::<Shared, _>(|s, _| {
                    let case = s.platform.path_case();
                    for file in files {
                        s.session.recent_files.visit(&file.to_string_lossy(), case);
                    }
                    s.session_dirty = true;
                });
            }
            ListEvent::Undo(entry) => self.record_undo(entry.clone(), cx),
            ListEvent::Transfer { kind, paths, read_only, target } => {
                self.transfer_paths_to(*kind, paths.clone(), *read_only, target.clone(), cx);
            }
            ListEvent::Trash { paths, ask } => self.trash_thrown(paths.clone(), *ask, window, cx),
            // "Open 42 files?": the first button opens them.
            ListEvent::ConfirmOpen(n) => {
                let n = *n;
                let confirm = cx.new(|cx| crate::dialogs::confirm::Confirm::open_files(n, cx));
                self.open_confirm(
                    confirm,
                    move |_, chosen, _, cx| {
                        if chosen == 0 {
                            list.update(cx, |l, cx| l.open_selected_confirmed(cx));
                        }
                    },
                    window,
                    cx,
                );
            }
            // Only for the list in front, and not over another dialog (several restored tabs on one server).
            ListEvent::NeedsLogin(folder) if !self.has_dialog() && self.active_list().as_ref() == Some(&list) => {
                let address = folder.to_string_lossy().into_owned();
                self.open_connect_server(Some((address, String::new())), window, cx);
            }
            ListEvent::NeedsLogin(_) => {}
            ListEvent::RemoteEdited { local, remote } => self.ask_upload(local.clone(), remote.clone(), window, cx),
            // The drag is GPUI's own (`crate::drop`): rows start it themselves.
            ListEvent::Navigated { .. }
            | ListEvent::Shown(_)
            | ListEvent::LookChanged
            | ListEvent::ContextMenu(_)
            | ListEvent::AltUsed => {}
        }
    }

    /// Commands acting on the file list of the active tab (and list settings shared by all lists).
    pub(super) fn run_list_command(&mut self, cmd: Cmd, _window: &mut Window, cx: &mut Context<Self>) {
        match cmd {
            Cmd::HiddenItems => toggle(cx, |s| &mut s.show_hidden),
            Cmd::SizeColumnsToFit => {
                if let Some(list) = self.active_list() {
                    list.update(cx, |l, cx| l.size_columns_to_fit(cx));
                }
            }
            Cmd::ShowThumbnails => toggle(cx, |s| &mut s.show_thumbnails),
            Cmd::AlternatingRows => toggle(cx, |s| &mut s.alternating_rows),
            // Every list sorts again before the next frame (`FileList::sync_settings`).
            Cmd::FolderPlacement(placement) => cx.update_global::<Shared, _>(|s, _| {
                s.settings.folder_placement = placement;
                s.save_settings();
            }),
            Cmd::TimelineVertical => toggle(cx, |s| &mut s.timeline_vertical),
            Cmd::MetroVertical => toggle(cx, |s| &mut s.metro_vertical),
            // Every calendar counts by the new date before the next frame (`calendar_sync`).
            Cmd::CalendarDate(kind) => cx.update_global::<Shared, _>(|s, _| {
                s.settings.calendar_date = kind;
                s.save_settings();
            }),
            Cmd::FsnMap => toggle(cx, |s| &mut s.fsn_map),
            Cmd::PlatCleanup => toggle(cx, |s| &mut s.plat.cleanup),
            Cmd::CompareIgnoreHour => toggle(cx, |s| &mut s.compare.ignore_hour),
            Cmd::CompareSubfolders => toggle(cx, |s| &mut s.compare.subfolders),
            Cmd::CompareNavigateTogether => toggle(cx, |s| &mut s.compare_navigate_together),
            // Comparing again with the new options happens before the next frame (`sync_compare`).
            Cmd::CompareMode(mode) => cx.update_global::<Shared, _>(|s, _| {
                s.settings.compare.mode = mode;
                s.save_settings();
            }),
            Cmd::SortBy(_) | Cmd::SortDescending(_) => {
                let mut sort = self.active_sort(cx);
                match cmd {
                    Cmd::SortBy(key) if sort.key != key => {
                        sort.key = key;
                        sort.descending = key.starts_descending();
                    }
                    Cmd::SortDescending(descending) => sort.descending = descending,
                    _ => {}
                }
                // For the active tab (kept while it browses).
                if let Some(list) = self.active_list() {
                    list.update(cx, |l, cx| l.sort_by_user(sort, cx));
                }
            }
            _ => {
                let Some(list) = self.active_list() else { return };
                list.update(cx, |l, cx| list_command(l, cmd, cx));
            }
        }
    }

    /// The sort order of the active tab's list (the default sort order while it has none).
    pub fn active_sort(&self, cx: &gpui::App) -> SortOrder {
        match self.active_list() {
            Some(list) => list.read(cx).sort(),
            None => Shared::get(cx).settings.sort,
        }
    }

    /// "Group by" of the active tab's list (the default grouping while it has none).
    pub fn active_group_by(&self, cx: &gpui::App) -> filemar_core::listing::group::GroupBy {
        match self.active_list() {
            Some(list) => list.read(cx).group_by(),
            None => Shared::get(cx).settings.group_by,
        }
    }

    /// How many items are selected in the active list and how many of them are favorites.
    pub fn selected_favorites(&self, cx: &gpui::App) -> (usize, usize) {
        let Some(list) = self.active_list() else { return (0, 0) };
        let items = list.read(cx).selected_items();
        let shared = Shared::get(cx);
        let (s, case) = (&shared.settings, shared.platform.path_case());
        let favorite =
            |(path, _): &(std::path::PathBuf, bool)| s.favorites.contains_path(&path.to_string_lossy(), case);
        (items.len(), items.iter().filter(|i| favorite(i)).count())
    }

    /// Adds the selected files and folders to the favorites (`add`) or removes them.
    pub(super) fn favorite_selection(&mut self, add: bool, cx: &mut Context<Self>) {
        let Some(list) = self.active_list() else { return };
        let items = list.read(cx).selected_items();
        cx.update_global::<Shared, _>(|s, _| {
            let case = s.platform.path_case();
            for (path, dir) in &items {
                let (list, path) = (&mut s.settings.favorites, path.to_string_lossy());
                if add {
                    list.add(Favorite::new(&path, !*dir), case);
                } else {
                    list.remove_path(&path, case);
                }
            }
            s.save_settings();
        });
    }

    /// Whether a list command can run now (`None`: not a list command, or no list is shown). The one place for the
    /// rules of the item and folder commands: menus, toolbars, palette, keyboard and running them all ask here.
    pub fn list_command_enabled(&self, cmd: Cmd, cx: &gpui::App) -> Option<bool> {
        let list = self.active_list()?;
        let l = list.read(cx);
        let ro = l.is_read_only();
        // On a server: no tools that need the files on this computer.
        let local = l.has_local_items();
        Some(match cmd {
            // Books selected below the folder (the library) are not renamed in place or in a batch.
            Cmd::Rename => l.has_selection() && l.items_editable() && l.deep_count() == 0,
            Cmd::Delete | Cmd::DeletePermanently | Cmd::Cut => l.has_selection() && l.items_removable(),
            Cmd::RenameMultiple => l.selected_count() > 1 && (local || l.in_saved_search()) && l.deep_count() == 0,
            // Files only: folders and server items gray it out.
            Cmd::CompareFiles => l.can_compare_files(),
            Cmd::Paste | Cmd::NewFolder | Cmd::NewTextDocument => !ro,
            Cmd::PasteIntoFolder => !ro && self.selected_single_folder(cx).is_some(),
            Cmd::Copy | Cmd::CopyTo => l.has_selection(),
            Cmd::MoveTo => l.has_selection() && l.items_removable(),
            Cmd::CopyToOtherHalf => l.has_selection() && self.other_half_folder().is_some(),
            Cmd::MoveToOtherHalf => l.has_selection() && l.items_removable() && self.other_half_folder().is_some(),
            // The system knows nothing of items on a server or in an archive.
            Cmd::ShowMoreOptions => local,
            Cmd::FolderColor(_) => l.selected_folders() > 0 && local,
            Cmd::ToggleTag(n) => {
                let tags = Shared::get(cx).settings.tags.as_ref().map_or(0, Vec::len);
                l.has_selection() && l.tags_writable() && usize::from(n) <= tags
            }
            Cmd::ExtractHere | Cmd::ExtractTo => l.can_extract(),
            Cmd::RunAsAdmin => l.selected_count() == 1 && l.selected_folders() == 0 && local,
            // A file, or a folder: the selected one or the shown one.
            Cmd::OpenWith if !local && !ro => l.selected_count() == 1 && l.selected_folders() == 0,
            Cmd::OpenWith => l.selected_count() <= 1 && !ro,
            // Gray while every column already has its auto width.
            Cmd::SizeColumnsToFit => l.mode() == filemar_core::settings::ViewMode::Details && l.has_column_widths(),
            Cmd::OpenInSystemFileManager | Cmd::DiskUsage | Cmd::OpenInTerminal => local,
            Cmd::CalculateFolderSizes => local && l.shows_folders(),
            Cmd::SelectNone => l.has_selection(),
            // Groups are drawn by the details view only; a zoom step at the end of the range changes nothing.
            Cmd::GroupBy(_) => l.mode() == filemar_core::settings::ViewMode::Details,
            Cmd::Zoom(larger) => l.can_zoom(larger),
            Cmd::CompressToZip | Cmd::CreateShortcut => l.has_selection() && local,
            Cmd::Open => l.has_selection() || l.has_picked(),
            Cmd::SelectDuplicates(_) => l.has_duplicate_groups(),
            Cmd::ReplaceWithHardLinks => l.in_compare_view() && l.has_selection(),
            Cmd::SelectDifferences
            | Cmd::GoToDifference(_)
            | Cmd::SortBy(filemar_core::listing::sort::SortKey::Compare) => l.is_comparing(),
            Cmd::OpenInNewTab | Cmd::OpenInNewTabGroup => l.selected_folders() > 0 || l.picked_folders() > 0,
            // The selected folders, or the shown one while nothing is selected.
            Cmd::OpenInNewWindow => !l.has_selection() || l.selected_folders() > 0,
            Cmd::OpenFileLocation => l.can_open_location(),
            Cmd::OpenLinkTarget => l.selected_link(),
            Cmd::TimelineVertical => l.mode() == filemar_core::settings::ViewMode::Timeline,
            Cmd::MetroVertical => l.mode() == filemar_core::settings::ViewMode::Metro,
            Cmd::CalendarDate(_) => l.mode() == filemar_core::settings::ViewMode::Calendar,
            Cmd::LandscapeBirdsEye => {
                matches!(l.mode(), filemar_core::settings::ViewMode::Landscape | filemar_core::settings::ViewMode::Fsn)
            }
            Cmd::FsnPrune => l.can_prune(),
            Cmd::FsnUnprune => l.can_unprune(),
            Cmd::FsnMatch(_) => l.has_fsn_matches(),
            Cmd::FsnMap => l.mode() == filemar_core::settings::ViewMode::Fsn,
            Cmd::FpsAutomap | Cmd::FpsFind | Cmd::FpsTeleport | Cmd::FpsInventory => l.is_fps(),
            Cmd::FpsPickUp => l.fps_can_pick_up(),
            Cmd::FpsDrop(_) => l.fps_carries() && !ro,
            Cmd::FpsEmptyInventory => l.fps_carries(),
            Cmd::PlatMap | Cmd::PlatOverview | Cmd::PlatFind | Cmd::PlatTravel | Cmd::PlatBackpack => l.is_plat(),
            Cmd::PlatCleanup => l.is_plat(),
            Cmd::PlatPickUp => l.plat_can_pick_up(),
            Cmd::PlatDrop(_) => l.plat_carries() && !ro,
            Cmd::PlatEmptyBackpack => l.plat_carries(),
            Cmd::PlatThrowAway => l.plat_can_discard(),
            // Saving again only when the list shows another look than the saved one.
            Cmd::SaveFolderView => matches!(l.folder_view_state(), FolderViewState::Unsaved | FolderViewState::Changed),
            Cmd::ForgetFolderView => matches!(l.folder_view_state(), FolderViewState::Saved | FolderViewState::Changed),
            Cmd::AddToFavorites | Cmd::RemoveFromFavorites => {
                let (selected, favorites) = self.selected_favorites(cx);
                if cmd == Cmd::AddToFavorites { selected > favorites && !ro } else { favorites > 0 }
            }
            _ => return None,
        })
    }

    /// Check mark of a list command (`None`: not a toggle or choice of the list).
    pub fn list_command_checked(&self, cmd: Cmd, cx: &gpui::App) -> Option<bool> {
        let s = &Shared::get(cx).settings;
        match cmd {
            Cmd::HiddenItems => Some(s.show_hidden),
            Cmd::ShowThumbnails => Some(s.show_thumbnails),
            Cmd::AlternatingRows => Some(s.alternating_rows),
            Cmd::FolderPlacement(placement) => Some(s.folder_placement == placement),
            Cmd::TimelineVertical => Some(s.timeline_vertical),
            Cmd::MetroVertical => Some(s.metro_vertical),
            Cmd::CalendarDate(kind) => Some(s.calendar_date == kind),
            Cmd::FsnMap => Some(s.fsn_map),
            Cmd::PlatCleanup => Some(s.plat.cleanup),
            Cmd::LandscapeBirdsEye => self.active_list().map(|l| l.read(cx).in_birds_eye()),
            Cmd::SortBy(key) => Some(self.active_sort(cx).key == key),
            Cmd::SortDescending(descending) => Some(self.active_sort(cx).descending == descending),
            Cmd::View(mode) => self.active_list().map(|l| l.read(cx).mode() == mode),
            Cmd::SplitView => Some(self.tabs.active_partner().is_some()),
            Cmd::CompareLists => Some(self.compare.on && self.tabs.active_partner().is_some()),
            Cmd::CompareMode(mode) => Some(s.compare.mode == mode),
            Cmd::CompareIgnoreHour => Some(s.compare.ignore_hour),
            Cmd::CompareSubfolders => Some(s.compare.subfolders),
            Cmd::CompareNavigateTogether => Some(s.compare_navigate_together),
            _ => None,
        }
    }
}

/// Flips a boolean setting and saves it (every list follows the settings).
fn toggle(cx: &mut Context<Root>, field: impl FnOnce(&mut filemar_core::settings::Settings) -> &mut bool) {
    cx.update_global::<Shared, _>(|s, _| {
        let value = field(&mut s.settings);
        *value = !*value;
        s.save_settings();
    });
}

fn list_command(l: &mut FileList, cmd: Cmd, cx: &mut Context<FileList>) {
    match cmd {
        Cmd::Open => l.open_selected(cx),
        Cmd::OpenInNewTab => l.open_selected_in_new_tabs(cx),
        Cmd::OpenFileLocation => l.open_file_location(cx),
        Cmd::OpenLinkTarget => l.open_link_target(),
        Cmd::OpenInTerminal => l.open_terminal(),
        Cmd::CreateShortcut => l.create_shortcuts(),
        Cmd::Refresh => l.refresh(cx),
        Cmd::SelectAll => l.select_all(cx),
        Cmd::SelectNone => l.select_none(cx),
        Cmd::InvertSelection => l.invert_selection(cx),
        Cmd::SelectDifferences => l.select_differences(cx),
        Cmd::SelectDuplicates(rule) => l.select_duplicates(rule, cx),
        Cmd::GoToDifference(next) => l.go_to_difference(next, cx),
        Cmd::Rename if l.is_renaming() => l.next_rename_part(cx),
        Cmd::Rename if l.selected_count() <= 1 => l.begin_rename(cx),
        Cmd::NewFolder => l.create_new(true),
        Cmd::NewTextDocument => l.create_new(false),
        Cmd::CopyPath => l.copy_paths(PathFormat::Full, cx),
        Cmd::CopyName => l.copy_paths(PathFormat::Name, cx),
        Cmd::CalculateFolderSizes => l.calculate_folder_sizes(),
        Cmd::View(mode) => l.set_mode(mode, cx),
        Cmd::Zoom(larger) => l.zoom(larger, cx),
        Cmd::LandscapeBirdsEye => l.toggle_birds_eye(cx),
        Cmd::FsnPrune => l.fsn_prune(cx),
        Cmd::FsnUnprune => l.fsn_unprune(cx),
        Cmd::FsnMatch(next) => l.fsn_go_to_match(next, cx),
        Cmd::FpsAutomap => l.fps_show_automap(cx),
        Cmd::FpsFind => l.fps_show_find(cx),
        Cmd::FpsTeleport => l.fps_show_teleporters(cx),
        Cmd::FpsInventory => l.fps_show_inventory(cx),
        Cmd::FpsPickUp => l.fps_pick_up_selection(cx),
        Cmd::FpsDrop(moving) => l.fps_drop_here(moving, cx),
        Cmd::FpsEmptyInventory => l.fps_let_go(cx),
        Cmd::PlatMap => l.plat_show_map(cx),
        Cmd::PlatOverview => l.plat_show_overview(cx),
        Cmd::PlatFind => l.plat_show_find(cx),
        Cmd::PlatTravel => l.plat_show_travel(cx),
        Cmd::PlatBackpack => l.plat_show_backpack(cx),
        Cmd::PlatPickUp => l.plat_pick_up_selection(cx),
        Cmd::PlatDrop(moving) => l.plat_drop_here(moving, cx),
        Cmd::PlatEmptyBackpack => l.plat_let_go(cx),
        Cmd::PlatThrowAway => l.plat_discard(cx),
        Cmd::SaveFolderView => l.save_folder_view(cx),
        Cmd::ForgetFolderView => l.forget_folder_view(cx),
        Cmd::FolderColor(index) => {
            let color = (index != NO_FOLDER_COLOR).then(|| PALETTE[index as usize % PALETTE.len()].1);
            l.set_folder_color(color, cx);
        }
        Cmd::ParentFolder => l.go_up(cx),
        _ => return,
    }
    cx.notify();
}

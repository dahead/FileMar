//! The window's side of the file list: the list's events the window handles (column menu, new tabs, recent files,
//! …) and the commands that act on the active tab's list, with their enabled and checked state.

use super::Root;
use crate::commands::{Cmd, NO_FOLDER_COLOR};
use crate::list::{FileList, ListEvent};
use crate::shared::Shared;
use filemar_core::copy_path::PathFormat;
use filemar_core::folder_colors::PALETTE;
use filemar_core::history::FolderList as _;
use filemar_core::listing::sort::SortOrder;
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
                let entries = list.read(cx).column_menu_entries(cx);
                self.open_menu(entries, *at, window, cx);
            }
            ListEvent::OpenInNewTab(path) => {
                // Like a browser's middle click: the new tab opens behind the current one.
                self.tabs.open(path.clone(), None, None, false);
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
            ListEvent::PluginCommand(key) => self.run_plugin_command(key, None, cx),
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
            // The drag is GPUI's own (`crate::drop`): rows start it themselves.
            ListEvent::Navigated { .. } | ListEvent::Shown(_) | ListEvent::ContextMenu(_) => {}
        }
    }

    /// Commands acting on the file list of the active tab (and list settings shared by all lists).
    pub(super) fn run_list_command(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) {
        match cmd {
            // One of filemar's views ends a plugin's view of the tab.
            Cmd::View(_) if self.active_view_surface(cx).is_some() => {
                self.pick_view_surface(None, window, cx);
                let Some(list) = self.active_list() else { return };
                list.update(cx, |l, cx| list_command(l, cmd, cx));
            }
            Cmd::HiddenItems => toggle(cx, |s| &mut s.show_hidden),
            Cmd::ShowThumbnails => toggle(cx, |s| &mut s.show_thumbnails),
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
                // The active tab sorts; new tabs start with the same order (like FileMan).
                if let Some(list) = self.active_list() {
                    list.update(cx, |l, cx| {
                        if l.plugin_sort().is_some() {
                            // A built-in key ends sorting by a plugin column; the direction applies to either.
                            let key =
                                if matches!(cmd, Cmd::SortBy(_)) { None } else { l.plugin_sort().map(str::to_owned) };
                            l.set_plugin_sort(key, sort.descending, cx);
                        }
                        l.set_sort(sort, cx);
                    });
                }
                cx.update_global::<Shared, _>(|s, _| {
                    s.settings.sort = sort;
                    s.save_settings();
                });
            }
            _ => {
                let Some(list) = self.active_list() else { return };
                list.update(cx, |l, cx| list_command(l, cmd, cx));
            }
        }
    }

    /// The sort order of the active tab's list (the default for new tabs while it has none).
    pub fn active_sort(&self, cx: &gpui::App) -> SortOrder {
        match self.active_list() {
            Some(list) => list.read(cx).sort(),
            None => Shared::get(cx).settings.sort,
        }
    }

    /// How many items are selected in the active list and how many of them are favorites.
    pub fn selected_favorites(&self, cx: &gpui::App) -> (usize, usize) {
        if let Some(counts) = self.selected_node_favorites(cx) {
            return counts;
        }
        let Some(list) = self.active_list() else { return (0, 0) };
        let items = list.read(cx).selected_items();
        let shared = Shared::get(cx);
        let (s, case) = (&shared.settings, shared.platform.path_case());
        let favorite = |(path, dir): &(std::path::PathBuf, bool)| {
            let list = if *dir { &s.favorites } else { &s.favorite_files };
            let path = path.to_string_lossy();
            list.iter().any(|f| case.eq(f, &path))
        };
        (items.len(), items.iter().filter(|i| favorite(i)).count())
    }

    /// Adds the selected files and folders to the favorites (`add`) or removes them (FileMan's item menu).
    pub(super) fn favorite_selection(&mut self, add: bool, cx: &mut Context<Self>) {
        if self.favorite_selected_nodes(add, cx) {
            return;
        }
        let Some(list) = self.active_list() else { return };
        let items = list.read(cx).selected_items();
        cx.update_global::<Shared, _>(|s, _| {
            let case = s.platform.path_case();
            for (path, dir) in &items {
                let list = if *dir { &mut s.settings.favorites } else { &mut s.settings.favorite_files };
                let path = path.to_string_lossy();
                if add {
                    list.add_folder(&path, case);
                } else {
                    list.remove_folder(&path, case);
                }
            }
            s.save_settings();
        });
    }

    /// Whether a list command can run now (`None`: not a list command).
    pub fn list_command_enabled(&self, cmd: Cmd, cx: &gpui::App) -> Option<bool> {
        let list = self.active_list()?;
        let l = list.read(cx);
        let ro = l.is_read_only();
        let no_new = !l.accepts_new_items();
        // Entries of a virtual file system without a real path: nothing on the disk to copy, show or follow
        // (Properties show what such a node has).
        let on_disk = l.selection_summary().virtual_entries == 0;
        Some(match cmd {
            Cmd::Copy | Cmd::OpenLinkTarget | Cmd::OpenFileLocation if !on_disk => false,
            Cmd::Rename | Cmd::Delete | Cmd::DeletePermanently | Cmd::Cut => {
                l.may_change_selected(crate::list::change_capability(cmd))
            }
            Cmd::RenameMultiple => l.selected_count() > 1 && !ro,
            Cmd::Paste
            | Cmd::PasteAsLink
            | Cmd::PasteAsHardLink
            | Cmd::NewFolder
            | Cmd::NewTextDocument
            | Cmd::PasteIntoFolder
                if no_new =>
            {
                false
            }
            Cmd::FolderColor(_) => l.selected_folders() > 0 && !ro,
            Cmd::ExtractHere | Cmd::ExtractTo => l.selected_archives() > 0,
            Cmd::OpenWith | Cmd::RunAsAdmin => l.selected_count() == 1 && l.selected_folders() == 0 && !ro,
            Cmd::CalculateFolderSizes => !ro,
            Cmd::OpenInSystemFileManager | Cmd::DiskUsage | Cmd::OpenInTerminal => !no_new,
            Cmd::CompressToZip | Cmd::CreateShortcut => l.has_selection() && !no_new,
            Cmd::Open | Cmd::Copy => l.has_selection(),
            Cmd::CopyHash => l.selected_files() > 0 && !ro,
            Cmd::OpenInNewTab => l.selected_folders() > 0,
            Cmd::Properties => l.has_selection() || !l.in_vfs_level(),
            Cmd::OpenFileLocation => l.can_open_location(),
            Cmd::OpenLinkTarget => l.selected_link(),
            Cmd::AddToFavorites | Cmd::RemoveFromFavorites => {
                let (selected, favorites) = self.selected_favorites(cx);
                // Nodes become favorites wherever their level offers it, read-only or not.
                let writable = !ro || l.in_vfs_level();
                if cmd == Cmd::AddToFavorites { selected > favorites && writable } else { favorites > 0 }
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
            Cmd::SortBy(key) => {
                // Sorted by a plugin column: none of the built-in keys is checked.
                let plugin = self.active_list().is_some_and(|l| l.read(cx).plugin_sort().is_some());
                Some(!plugin && self.active_sort(cx).key == key)
            }
            Cmd::SortDescending(descending) => Some(self.active_sort(cx).descending == descending),
            Cmd::View(mode) => {
                let surface = self.active_view_surface(cx).is_some();
                self.active_list().map(|l| !surface && l.read(cx).mode() == mode)
            }
            Cmd::SecondList => Some(self.second.is_some()),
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
        Cmd::InvertSelection => l.invert_selection(cx),
        Cmd::Rename if l.selected_count() <= 1 => l.begin_rename(cx),
        Cmd::NewFolder => l.create_new(true),
        Cmd::NewTextDocument => l.create_new(false),
        Cmd::CopyPath => l.copy_paths(PathFormat::Full, cx),
        Cmd::CopyPathAs(format) => l.copy_paths(format, cx),
        Cmd::CopyHash => {
            let algorithm = Shared::get(cx).settings.hash_algorithm;
            l.copy_hashes(algorithm, cx);
        }
        Cmd::CalculateFolderSizes => l.calculate_folder_sizes(),
        Cmd::View(mode) => l.set_mode(mode, cx),
        Cmd::Zoom(larger) => l.zoom(larger, cx),
        Cmd::FolderColor(index) => {
            let color = (index != NO_FOLDER_COLOR).then(|| PALETTE[index as usize % PALETTE.len()].1);
            l.set_folder_color(color, cx);
        }
        Cmd::ParentFolder => l.go_up(cx),
        _ => return,
    }
    cx.notify();
}

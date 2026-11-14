//! What the commands do with the list: open, go up, select, change the view and zoom, folder colors, copy paths.

use super::receive::Async;
use super::{FileList, ListEvent};
use crate::shared::Shared;
use filemar_core::folder_colors::Rgb;
use filemar_core::naming::unique_name;
use filemar_core::rename::RenameSource;
use filemar_core::settings::ViewMode;
use filemar_core::tr_mark;
use filemar_platform::ParentWindow;
use gpui::{BorrowAppContext as _, Context};
use std::collections::HashSet;
use std::path::PathBuf;

/// Opening more files at once than this asks first.
const MAX_OPEN_AT_ONCE: usize = 16;

impl FileList {
    pub fn has_selection(&self) -> bool {
        self.sel.count() > 0
    }

    pub fn selected_count(&self) -> usize {
        self.sel.count()
    }

    /// Number of selected archives that can be extracted.
    pub fn selected_archives(&self) -> usize {
        self.selection_summary().archives
    }

    /// Items inside a ZIP file and in virtual folders cannot be changed, except in a plugin's editable one
    /// ([`Self::accepts_new_items`]: nothing can be created in any virtual folder).
    pub fn is_read_only(&self) -> bool {
        crate::archive::in_archive(&self.folder) || self.read_only_virtual()
    }

    /// Number of selected folders (folder colors apply to folders only).
    pub fn selected_folders(&self) -> usize {
        self.selection_summary().folders
    }

    /// Enter / double-click: a single folder (or ZIP file) is opened in the list, files with their default
    /// application. Opening many files at once emits [`ListEvent::ConfirmOpen`] first.
    pub fn open_selected(&mut self, cx: &mut Context<Self>) {
        self.open_items(false, cx);
    }

    /// Opens the selection after the user confirmed opening many files.
    pub fn open_selected_confirmed(&mut self, cx: &mut Context<Self>) {
        self.open_items(true, cx);
    }

    fn open_items(&mut self, confirmed: bool, cx: &mut Context<Self>) {
        let mut items: Vec<u32> = self.sel.in_order(&self.view).collect();
        // What a plugin's node does when activated is its plugin's matter where its type says so.
        if self.activate_nodes(&mut items, filemar_plugin_api::abi::ACTIVATE_DEFAULT, cx) && items.is_empty() {
            return;
        }
        if let [item] = items[..]
            && (self.listing.item(item as usize).is_dir()
                || crate::archive::is_archive_name(self.listing.name(item as usize)))
        {
            let path = self.item_path(item as usize);
            self.note_entered(item as usize);
            self.navigate(path, cx);
            return;
        }
        // A plugin's node that is no container shows what it holds in a tab of its own.
        self.open_nodes(&items, cx);
        let files: Vec<_> = items
            .iter()
            .filter(|&&i| !self.listing.item(i as usize).is_dir() && !self.is_virtual_entry(i as usize))
            .map(|&i| self.item_path(i as usize))
            .collect();
        if files.is_empty() {
            return;
        }
        if files.len() > MAX_OPEN_AT_ONCE && !confirmed {
            cx.emit(ListEvent::ConfirmOpen(files.len()));
            return;
        }
        if !self.is_read_only() {
            // Files inside a ZIP file have no lasting path: they are not remembered.
            cx.emit(ListEvent::Opened(files.clone()));
        }
        self.open_files(files);
    }

    /// Opens `files` with their default applications on a worker (items of a ZIP file are extracted first);
    /// errors show in the status bar.
    pub fn open_files(&self, files: Vec<PathBuf>) {
        let (platform, send) = (self.platform, self.sender());
        let _ = std::thread::Builder::new().name("open".into()).spawn(move || {
            let files = match crate::archive::materialize(&files) {
                Ok(files) => files,
                Err(e) => return send(Async::Error(filemar_core::tf!("Cannot extract from the archive: {}", e))),
            };
            let single = files.len() == 1;
            for path in files {
                // A shortcut to a folder opens the folder here (FileMan), not in the system's file manager.
                if let Some(target) = platform.shortcut_target(&path).filter(|t| t.is_dir()) {
                    send(Async::OpenFolder(target, !single));
                    continue;
                }
                if let Err(e) = platform.open(&path, ParentWindow::default()) {
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    send(Async::Error(filemar_core::tf!("Cannot open “{}”: {}", name, e)));
                }
            }
        });
    }

    /// Where a context menu opened with the keyboard appears (window coordinates): below the start of the cursor
    /// item, if it is in view.
    pub fn context_anchor(&self) -> Option<gpui::Point<gpui::Pixels>> {
        let cursor = self.sel.cursor?;
        let row = super::selection::row_of(&self.view, cursor)?;
        let rect = self.layout.item_rect(row).translate(self.origin);
        let at = super::geom::v2(rect.left() + 24.0, rect.bottom());
        self.body.contains(at).then(|| at.to_point())
    }

    /// The cursor if it is selected, else the first selected item.
    fn focused_item(&self) -> Option<u32> {
        self.sel.cursor.filter(|&c| self.sel.is_selected(c)).or_else(|| self.sel.in_order(&self.view).next())
    }

    /// The path of the focused item as plugins are told it: an entry of a virtual file system by its address.
    pub fn focused_path(&self) -> Option<PathBuf> {
        self.focused_item().map(|item| self.item_path(item as usize))
    }

    /// The focused item for previews.
    pub fn current_item(&self) -> Option<(PathBuf, bool)> {
        let item = self.focused_item()?;
        // A plugin's node goes by its path: the preview asks its plugin what it is and reads what it holds.
        Some((self.item_path(item as usize), self.listing.item(item as usize).is_dir()))
    }

    /// What batch rename needs: the folder, the selected items in view order and the name keys of the folder's
    /// items. `None` when the selection spans several folders (search results).
    pub fn rename_sources(&self) -> Option<(PathBuf, Vec<RenameSource>, HashSet<String>)> {
        let items: Vec<u32> = self.sel.in_order(&self.view).collect();
        let folder = self.item_folder(*items.first()? as usize);
        if self.search.is_some() && items.iter().any(|&i| self.item_folder(i as usize) != folder) {
            return None;
        }
        let sources = items
            .iter()
            .map(|&i| {
                let it = self.listing.item(i as usize);
                RenameSource {
                    name: self.listing.name(i as usize).to_owned(),
                    is_dir: it.is_dir(),
                    modified: it.modified,
                }
            })
            .collect();
        let case = self.platform.path_case();
        let existing = (0..self.listing.len())
            .filter(|&i| !self.listing.item(i).is_removed() && (self.search.is_none() || self.item_folder(i) == folder))
            .map(|i| case.key(self.listing.name(i)).into_owned())
            .collect();
        Some((folder, sources, existing))
    }

    /// Full paths of the selected items, in view order.
    pub fn selected_paths(&self) -> Vec<PathBuf> {
        self.sel.in_order(&self.view).map(|i| self.item_path(i as usize)).collect()
    }

    /// Shows a message in the status bar (`error`: in the error color).
    pub fn show_message(&mut self, text: String, error: bool, cx: &mut Context<Self>) {
        self.message = Some((text, error));
        cx.notify();
    }

    /// Creates "New folder" (or "New text document.txt" with `folder = false`) with the first free name on a
    /// worker; the new item is then selected and renamed.
    pub fn create_new(&mut self, folder: bool) {
        let (dir, send) = (self.folder.clone(), self.sender());
        let _ = std::thread::Builder::new().name("create".into()).spawn(move || {
            let name =
                filemar_core::i18n::t(if folder { tr_mark!("New folder") } else { tr_mark!("New text document.txt") });
            let path = unique_name(&dir, name, folder, "");
            let result = if folder { std::fs::create_dir(&path) } else { std::fs::File::create_new(&path).map(drop) };
            let created = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            send(match result {
                Ok(()) => Async::Created(created),
                Err(e) => Async::Error(filemar_core::tf!("Cannot create “{}”: {}", created, e)),
            });
        });
    }

    /// Writes `bytes` as a new file named like `name` (first free variant) on a worker; it is then selected and
    /// renamed like a new text document (pasted images and text).
    pub fn create_file_with(&mut self, name: &'static str, bytes: Vec<u8>) {
        let (dir, send) = (self.folder.clone(), self.sender());
        let _ = std::thread::Builder::new().name("create".into()).spawn(move || {
            use std::io::Write as _;
            let path = unique_name(&dir, name, false, "");
            let result = std::fs::File::create_new(&path).and_then(|mut f| f.write_all(&bytes));
            let created = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            send(match result {
                Ok(()) => Async::Created(created),
                Err(e) => Async::Error(filemar_core::tf!("Cannot create “{}”: {}", created, e)),
            });
        });
    }

    /// Ctrl+Enter: the selected folders open in new tabs ([`ListEvent::OpenInNewTab`] each).
    pub fn open_selected_in_new_tabs(&mut self, cx: &mut Context<Self>) {
        self.activate_selected(filemar_plugin_api::abi::ACTIVATE_NEW_TAB, cx);
        for path in self.selected_folder_paths() {
            cx.emit(ListEvent::OpenInNewTab(path));
        }
    }

    /// Shows the parent folder with the folder we came from selected.
    pub fn go_up(&mut self, cx: &mut Context<Self>) {
        let Some(parent) = filemar_core::virtual_folder::parent(&self.folder, true) else { return };
        if filemar_core::virtual_folder::vfs_level(&self.folder).is_some() {
            // The level we came from is an entry of its parent: selected there by its address, the level's path.
            let came_from = self.folder.to_str().map(str::to_owned);
            self.navigate(parent, cx);
            self.vfolder.reselect = came_from.map(|address| vec![address]);
            if self.loader.is_none() {
                self.apply_plugin_reselect();
            }
            return;
        }
        // In "This PC" a drive's item is named by its whole root path.
        let child = match self.folder.file_name() {
            Some(name) if !filemar_core::virtual_folder::is_this_pc(&parent) => name.to_string_lossy().into_owned(),
            _ => self.folder.to_string_lossy().into_owned(),
        };
        self.navigate(parent, cx);
        self.reselect = Some(vec![child]);
        if self.loader.is_none() {
            self.apply_reselect(cx);
        }
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.sel.select_all(&self.view);
        cx.notify();
    }

    pub fn invert_selection(&mut self, cx: &mut Context<Self>) {
        self.sel.invert(&self.view);
        cx.notify();
    }

    /// How many shown items match `patterns`.
    pub fn count_pattern(&self, patterns: &filemar_core::listing::filter::NamePatterns) -> usize {
        self.view.iter().filter(|&&i| patterns.matches(self.listing.lower(i as usize))).count()
    }

    /// Selects (or with `select = false` deselects) the shown items whose names match `patterns`. The cursor moves to the first match, so it is in view.
    pub fn select_by_pattern(
        &mut self,
        patterns: &filemar_core::listing::filter::NamePatterns,
        select: bool,
        cx: &mut Context<Self>,
    ) {
        let mut first = None;
        for &item in &self.view {
            if patterns.matches(self.listing.lower(item as usize)) {
                self.sel.set(item, select);
                first.get_or_insert(item);
            }
        }
        if let (Some(item), true) = (first, select) {
            self.sel.cursor = Some(item);
            self.sel.anchor = Some(item);
            self.scroll.to_item = Some(item);
        }
        cx.notify();
    }

    /// The selected items' paths (or the folder itself if nothing is selected), and for each entry of a virtual
    /// file system among them its index in that list with its address: its text is its plugin's to say.
    fn selected_path_texts(&self) -> (Vec<String>, Vec<(usize, PathBuf)>) {
        let mut entries = Vec::new();
        let mut paths: Vec<String> = Vec::new();
        for i in self.sel.in_order(&self.view) {
            let path = self.item_path(i as usize);
            if self.is_virtual_entry(i as usize) {
                entries.push((paths.len(), path.clone()));
            }
            paths.push(path.to_string_lossy().into_owned());
        }
        if paths.is_empty() {
            let shown = crate::plugins::vfs::address::display(&self.folder);
            paths.push(shown.unwrap_or_else(|| self.folder.to_string_lossy().into_owned()));
        }
        (paths, entries)
    }

    /// Copies the selected paths in `format` to the clipboard. An entry of a virtual file system is copied as the
    /// address its plugin gives it (asked on a worker), else its scheme, `://` and its segments.
    pub fn copy_paths(&self, format: filemar_core::copy_path::PathFormat, cx: &mut Context<Self>) {
        let (mut paths, entries) = self.selected_path_texts();
        let write = move |paths: &[String], cx: &mut gpui::App| {
            let style = filemar_core::copy_path::PathStyle::native();
            let text = filemar_core::copy_path::format_paths(paths.iter().map(String::as_str), format, style);
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        };
        if entries.is_empty() {
            return write(&paths, cx);
        }
        let asked = cx.background_executor().spawn(async move {
            let text = |(at, path): (usize, PathBuf)| (at, crate::plugins::vfs::address::entry_text(&path));
            entries.into_iter().map(text).collect::<Vec<_>>()
        });
        cx.spawn(async move |_, cx| {
            for (at, text) in asked.await {
                if let Some(text) = text {
                    paths[at] = text;
                }
            }
            cx.update(|cx| write(&paths, cx));
        })
        .detach();
    }

    /// Switches the view and remembers it for this folder (saved in the settings).
    pub fn set_mode(&mut self, mode: ViewMode, cx: &mut Context<Self>) {
        self.mode = mode;
        let (folder, case) = (self.folder.clone(), self.platform.path_case());
        cx.update_global::<Shared, _>(|s, _| {
            s.settings.set_folder_view(&folder, case, mode);
            s.save_settings();
        });
        if let Some(item) = self.sel.cursor {
            self.scroll.to_item = Some(item);
        }
        cx.notify();
    }

    /// The view the tab had (restored session): applies unless the folder has a view of its own.
    pub fn restore_view(&mut self, view: ViewMode, cx: &mut Context<Self>) {
        self.mode = Shared::get(cx).settings.view_for(&self.folder, self.platform.path_case(), Some(view));
        cx.notify();
    }

    /// One zoom step of the current view (`true` = larger icons and rows); saved in the settings.
    pub fn zoom(&mut self, larger: bool, cx: &mut Context<Self>) {
        let mode = self.mode;
        let size = Shared::get(cx).settings.icon_size(mode);
        let Some(size) = filemar_core::zoom::step(mode, size, larger) else { return };
        cx.update_global::<Shared, _>(|s, _| {
            s.settings.set_icon_size(mode, size);
            s.save_settings();
        });
        if let Some(item) = self.sel.cursor {
            self.scroll.to_item = Some(item);
        }
        cx.notify();
    }

    /// Sets (or with `None` removes) the color of the selected folders (saved in the settings).
    pub fn set_folder_color(&mut self, color: Option<Rgb>, cx: &mut Context<Self>) {
        let paths: Vec<PathBuf> = self.selected_folder_paths();
        cx.update_global::<Shared, _>(|s, _| {
            for path in &paths {
                s.settings.folder_colors.set(path, color);
            }
            s.save_settings();
        });
        self.update_colors(cx);
        cx.notify();
    }
}

//! What the commands do with the list: open, go up, select, change the view, folder colors, copy paths.

use super::{Async, FileList};
use filemar_core::folder_colors::Rgb;
use filemar_core::naming::unique_name;
use filemar_core::rename::RenameSource;
use filemar_core::settings::{Settings, ViewMode};
use filemar_platform::ParentWindow;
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

    /// Number of selected ZIP files (Extract).
    pub fn selected_zips(&self) -> usize {
        self.sel
            .in_order(&self.view)
            .filter(|&i| {
                !self.listing.item(i as usize).is_dir() && crate::archive::is_zip_name(self.listing.name(i as usize))
            })
            .count()
    }

    /// Items inside a ZIP file cannot be changed.
    pub fn is_read_only(&self) -> bool {
        crate::archive::in_zip(&self.folder) || filemar_core::virtual_folder::is_virtual(&self.folder)
    }

    /// Number of selected folders (folder colors apply to folders only).
    pub fn selected_folders(&self) -> usize {
        self.sel.in_order(&self.view).filter(|&i| self.listing.item(i as usize).is_dir()).count()
    }

    /// Enter / double-click: a single folder is opened in the list, files with their default application.
    pub fn open_selected(&mut self, settings: &Settings) {
        self.open_items(settings, false);
    }

    /// Opens the selection after the user confirmed opening many files.
    pub fn open_selected_confirmed(&mut self, settings: &Settings) {
        self.open_items(settings, true);
    }

    /// The number of files waiting for confirmation, once (the window shows the question).
    pub fn take_open_confirmation(&mut self) -> Option<usize> {
        self.confirm_open.take()
    }

    fn open_items(&mut self, settings: &Settings, confirmed: bool) {
        let items: Vec<u32> = self.sel.in_order(&self.view).collect();
        if let [item] = items[..]
            && (self.listing.item(item as usize).is_dir()
                || crate::archive::is_zip_name(self.listing.name(item as usize)))
        {
            let path = self.item_path(item as usize);
            self.navigate(path, settings);
            return;
        }
        let files: Vec<_> = items
            .iter()
            .filter(|&&i| !self.listing.item(i as usize).is_dir())
            .map(|&i| self.item_path(i as usize))
            .collect();
        if files.is_empty() {
            return;
        }
        if files.len() > MAX_OPEN_AT_ONCE && !confirmed {
            self.confirm_open = Some(files.len());
            return;
        }
        if !self.is_read_only() {
            // Files inside a ZIP file have no lasting path: they are not remembered.
            self.requests.push(super::ListRequest::Opened(files.clone()));
        }
        self.open_files(files);
    }

    /// Opens `files` with their default applications on a worker (items of a ZIP file are extracted first);
    /// errors show in the status bar.
    pub fn open_files(&self, files: Vec<std::path::PathBuf>) {
        let platform = self.platform;
        let tx = self.async_tx.clone();
        let ctx = self.ctx.clone();
        let _ = std::thread::Builder::new().name("open".into()).spawn(move || {
            // Items inside a ZIP file are extracted to a temporary folder first.
            let files = match crate::archive::materialize(&files) {
                Ok(files) => files,
                Err(e) => {
                    let _ = tx.send(Async::Error(filemar_core::tf!("Cannot extract from the ZIP file: {}", e)));
                    ctx.request_repaint();
                    return;
                }
            };
            for path in files {
                if let Err(e) = platform.open(&path, ParentWindow::default()) {
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let _ = tx.send(Async::Error(filemar_core::tf!("Cannot open “{}”: {}", name, e)));
                    ctx.request_repaint();
                }
            }
        });
    }

    /// Where a context menu opened with the keyboard appears: below the start of the cursor item, if it is in
    /// view.
    pub fn context_anchor(&self) -> Option<egui::Pos2> {
        let cursor = self.sel.cursor?;
        let row = super::selection::row_of(&self.view, cursor)?;
        let rect = self.layout.item_rect(row).translate(self.origin.to_vec2());
        Some(rect.left_bottom() + egui::vec2(24.0, 0.0))
    }

    /// The focused item for previews: the cursor if it is selected, else the first selected item.
    pub fn current_item(&self) -> Option<(PathBuf, bool)> {
        let item =
            self.sel.cursor.filter(|&c| self.sel.is_selected(c)).or_else(|| self.sel.in_order(&self.view).next())?;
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
    pub fn show_message(&mut self, text: String, error: bool) {
        self.message = Some((text, error));
    }

    /// Creates "New folder" (or "New text document.txt" with `folder = false`) with the first free name on a
    /// worker; the new item is then selected and renamed.
    pub fn create_new(&mut self, folder: bool) {
        let dir = self.folder.clone();
        let tx = self.async_tx.clone();
        let ctx = self.ctx.clone();
        let _ = std::thread::Builder::new().name("create".into()).spawn(move || {
            let name = filemar_core::i18n::t(if folder { "New folder" } else { "New text document.txt" });
            let path = unique_name(&dir, name, folder, "");
            let result = if folder { std::fs::create_dir(&path) } else { std::fs::File::create_new(&path).map(drop) };
            let created = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let _ = tx.send(match result {
                Ok(()) => Async::Created(created),
                Err(e) => Async::Error(filemar_core::tf!("Cannot create “{}”: {}", created, e)),
            });
            ctx.request_repaint();
        });
    }

    /// Ctrl+Enter: the selected folders open in new tabs.
    pub fn open_selected_in_new_tabs(&mut self) {
        let folders: Vec<_> = self
            .sel
            .in_order(&self.view)
            .filter(|&i| self.listing.item(i as usize).is_dir())
            .map(|i| self.item_path(i as usize))
            .collect();
        self.requests.extend(folders.into_iter().map(super::ListRequest::OpenInNewTab));
    }

    /// Shows the parent folder with the folder we came from selected.
    pub fn go_up(&mut self, settings: &Settings) {
        let Some(parent) = filemar_core::virtual_folder::parent(&self.folder, true) else { return };
        // In "This PC" a drive's item is named by its whole root path.
        let child = match self.folder.file_name() {
            Some(name) if !filemar_core::virtual_folder::is_this_pc(&parent) => {
                Some(name.to_string_lossy().into_owned())
            }
            _ => Some(self.folder.to_string_lossy().into_owned()),
        };
        self.navigate(parent, settings);
        self.reselect = child.map(|c| vec![c]);
    }

    pub fn select_all(&mut self) {
        self.sel.select_all(&self.view);
    }

    pub fn invert_selection(&mut self) {
        self.sel.invert(&self.view);
    }

    /// The selected items' paths (or the folder itself if nothing is selected) as text in `format`.
    pub fn selected_paths_as(&self, format: filemar_core::copy_path::PathFormat) -> String {
        let mut paths: Vec<String> =
            self.sel.in_order(&self.view).map(|i| self.item_path(i as usize).to_string_lossy().into_owned()).collect();
        if paths.is_empty() {
            paths.push(self.folder.to_string_lossy().into_owned());
        }
        let style = filemar_core::copy_path::PathStyle::native();
        filemar_core::copy_path::format_paths(paths.iter().map(String::as_str), format, style)
    }

    /// Switches the view and remembers it for this folder.
    pub fn set_mode(&mut self, mode: ViewMode, settings: &mut Settings) {
        self.mode = mode;
        settings.set_folder_view(&self.folder, self.platform.path_case(), mode);
        if let Some(item) = self.sel.cursor {
            self.scroll_to = Some(item);
        }
    }

    /// Sets (or with `None` removes) the color of the selected folders.
    pub fn set_folder_color(&mut self, color: Option<Rgb>, settings: &mut Settings) {
        let folders: Vec<u32> =
            self.sel.in_order(&self.view).filter(|&i| self.listing.item(i as usize).is_dir()).collect();
        for item in folders {
            let path = self.item_path(item as usize);
            settings.folder_colors.set(&path, color);
        }
        self.update_colors(settings);
    }
}

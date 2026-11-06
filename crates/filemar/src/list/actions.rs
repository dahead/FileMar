//! What the commands do with the list: open, go up, select, change the view, folder colors, copy paths.

use super::{Async, FileList};
use filemar_core::folder_colors::Rgb;
use filemar_core::naming::unique_name;
use filemar_core::settings::{Settings, ViewMode};
use filemar_platform::ParentWindow;
use std::path::PathBuf;

/// Opening more files at once than this needs a confirmation (phase 8 context menu); until then they are skipped.
const MAX_OPEN_AT_ONCE: usize = 16;

impl FileList {
    pub fn has_selection(&self) -> bool {
        self.sel.count() > 0
    }

    /// Number of selected folders (folder colors apply to folders only).
    pub fn selected_folders(&self) -> usize {
        self.sel.in_order(&self.view).filter(|&i| self.listing.item(i as usize).is_dir()).count()
    }

    /// Enter / double-click: a single folder is opened in the list, files with their default application.
    pub fn open_selected(&mut self, settings: &Settings) {
        let items: Vec<u32> = self.sel.in_order(&self.view).collect();
        if let [item] = items[..]
            && self.listing.item(item as usize).is_dir()
        {
            let path = self.listing.path(&self.folder, item as usize);
            self.navigate(path, settings);
            return;
        }
        let files: Vec<_> = items
            .iter()
            .filter(|&&i| !self.listing.item(i as usize).is_dir())
            .take(MAX_OPEN_AT_ONCE)
            .map(|&i| self.listing.path(&self.folder, i as usize))
            .collect();
        if files.is_empty() {
            return;
        }
        let platform = self.platform;
        let tx = self.async_tx.clone();
        let ctx = self.ctx.clone();
        let _ = std::thread::Builder::new().name("open".into()).spawn(move || {
            for path in files {
                if let Err(e) = platform.open(&path, ParentWindow::default()) {
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let _ = tx.send(Async::Error(format!("Cannot open “{name}”: {e}")));
                    ctx.request_repaint();
                }
            }
        });
    }

    /// Full paths of the selected items, in view order.
    pub fn selected_paths(&self) -> Vec<PathBuf> {
        self.sel.in_order(&self.view).map(|i| self.listing.path(&self.folder, i as usize)).collect()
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
            let name = if folder { "New folder" } else { "New text document.txt" };
            let path = unique_name(&dir, name, folder, "");
            let result = if folder { std::fs::create_dir(&path) } else { std::fs::File::create_new(&path).map(drop) };
            let created = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let _ = tx.send(match result {
                Ok(()) => Async::Created(created),
                Err(e) => Async::Error(format!("Cannot create “{created}”: {e}")),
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
            .map(|i| self.listing.path(&self.folder, i as usize))
            .collect();
        self.requests.extend(folders.into_iter().map(super::ListRequest::OpenInNewTab));
    }

    /// Shows the parent folder with the folder we came from selected.
    pub fn go_up(&mut self, settings: &Settings) {
        let Some(parent) = self.folder.parent().map(|p| p.to_path_buf()) else { return };
        let child = self.folder.file_name().map(|n| n.to_string_lossy().into_owned());
        self.navigate(parent, settings);
        self.reselect = child.map(|c| vec![c]);
    }

    pub fn select_all(&mut self) {
        self.sel.select_all(&self.view);
    }

    pub fn invert_selection(&mut self) {
        self.sel.invert(&self.view);
    }

    /// Full paths of the selected items (or the folder itself if nothing is selected), one per line.
    pub fn selected_paths_text(&self) -> String {
        let mut paths: Vec<String> = self
            .sel
            .in_order(&self.view)
            .map(|i| self.listing.path(&self.folder, i as usize).to_string_lossy().into_owned())
            .collect();
        if paths.is_empty() {
            paths.push(self.folder.to_string_lossy().into_owned());
        }
        paths.join("\n")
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
            let path = self.listing.path(&self.folder, item as usize);
            settings.folder_colors.set(&path, color);
        }
        self.update_colors(settings);
    }
}

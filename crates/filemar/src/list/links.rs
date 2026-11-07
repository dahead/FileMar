//! "Open file location" (search results), "Create shortcut" and "Open in terminal" of the list.

use super::{Async, FileList};

use filemar_core::naming::unique_name;
use filemar_core::settings::Settings;
use std::path::PathBuf;

impl FileList {
    /// One search result is selected: its folder can be shown with it selected.
    pub fn can_open_location(&self) -> bool {
        self.search_scope().is_some() && self.selected_count() == 1
    }

    /// Shows the folder of the selected search result with the item selected.
    pub fn open_file_location(&mut self, settings: &Settings) {
        let Some(i) = self.sel.in_order(&self.view).next() else { return };
        let (folder, name) = (self.item_folder(i as usize), self.listing.name(i as usize).to_owned());
        self.navigate(folder, settings);
        self.reselect = Some(vec![name]);
    }

    /// The folder was opened from outside in this tab: shows it unfiltered (reading it again) and selects `select`
    /// once it is read.
    pub fn show_from_outside(&mut self, folder: PathBuf, select: Option<String>, settings: &Settings) {
        if self.search.is_some() {
            self.navigate(folder, settings);
        } else {
            self.reset_find();
            self.rebuild_view();
            self.refresh();
        }
        if let Some(name) = select {
            self.reselect = Some(vec![name]);
        }
    }

    /// Creates a shortcut to each selected item in the shown folder (Windows: "name - Shortcut.lnk"; elsewhere a
    /// symbolic link "Link to name") on a worker; the watcher shows them.
    pub fn create_shortcuts(&mut self) {
        let targets = self.selected_paths();
        if targets.is_empty() || self.is_read_only() {
            return;
        }
        let (platform, dir, tx, ctx) = (self.platform, self.folder.clone(), self.async_tx.clone(), self.ctx.clone());
        let lnk = platform.capabilities().shell_links;
        let _ = std::thread::Builder::new().name("create-link".into()).spawn(move || {
            for target in targets {
                let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let link: PathBuf = if lnk {
                    unique_name(&dir, &filemar_core::tf!("{} - Shortcut.lnk", name), false, "")
                } else {
                    unique_name(&dir, &filemar_core::tf!("Link to {}", name), target.is_dir(), "")
                };
                if let Err(e) = platform.create_link(&target, &link) {
                    let _ = tx.send(Async::Error(filemar_core::tf!("Cannot create a shortcut to “{}”: {}", name, e)));
                    ctx.request_repaint();
                    return;
                }
            }
        });
    }

    /// Full paths of the selected folders, in view order.
    pub fn selected_folder_paths(&self) -> Vec<PathBuf> {
        self.sel
            .in_order(&self.view)
            .filter(|&i| self.listing.item(i as usize).is_dir())
            .map(|i| self.item_path(i as usize))
            .collect()
    }

    /// Opens the system's terminal in the selected folder, or in the shown one.
    pub fn open_terminal(&self) {
        let dir = match self.selected_folder_paths().as_slice() {
            [one] => one.clone(),
            _ => self.folder.clone(),
        };
        let (platform, tx, ctx) = (self.platform, self.async_tx.clone(), self.ctx.clone());
        let _ = std::thread::Builder::new().name("open-terminal".into()).spawn(move || {
            if let Err(e) = platform.open_terminal(&dir) {
                let _ = tx.send(Async::Error(filemar_core::tf!("Cannot open a terminal: {}", e)));
                ctx.request_repaint();
            }
        });
    }
}

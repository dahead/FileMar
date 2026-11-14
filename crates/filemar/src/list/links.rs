//! "Open file location" (search results), "Open link target", "Create shortcut" and "Open in terminal" of the
//! list.

use super::FileList;
use super::receive::Async;

use filemar_core::naming::unique_name;
use gpui::Context;
use std::path::PathBuf;

impl FileList {
    /// One search result is selected: its folder can be shown with it selected.
    pub fn can_open_location(&self) -> bool {
        (self.search_scope().is_some() || self.in_plugin_folder()) && self.selected_count() == 1
    }

    /// Shows the folder of the selected search result (or item of a plugin's virtual folder) with the item selected.
    pub fn open_file_location(&mut self, cx: &mut Context<Self>) {
        let Some(i) = self.sel.in_order(&self.view).next() else { return };
        let (folder, name) = (self.item_folder(i as usize), self.listing.name(i as usize).to_owned());
        self.navigate(folder, cx);
        self.reselect = Some(vec![name]);
    }

    /// The folder was opened from outside in this tab: shows it unfiltered (reading it again) and selects `select`
    /// once it is read.
    pub fn show_from_outside(&mut self, folder: PathBuf, select: Option<String>, cx: &mut Context<Self>) {
        if self.search.is_some() || folder != self.folder {
            self.navigate(folder, cx);
        } else {
            self.reset_find();
            self.rebuild_view();
            self.refresh(cx);
        }
        if let Some(name) = select {
            self.reselect = Some(vec![name]);
        }
    }

    /// Exactly one item is selected and it is a symbolic link or junction.
    pub fn selected_link(&self) -> bool {
        let mut selected = self.sel.in_order(&self.view);
        matches!((selected.next(), selected.next()), (Some(i), None) if self.listing.item(i as usize).is_link())
    }

    /// Shows the selected link's target in its folder, selected (resolved on a worker; a relative target is
    /// relative to the link's folder).
    pub fn open_link_target(&self) {
        let Some(i) = self.sel.in_order(&self.view).next() else { return };
        let (link, send) = (self.item_path(i as usize), self.sender());
        let _ = std::thread::Builder::new().name("link-target".into()).spawn(move || {
            let target = match std::fs::read_link(&link) {
                Ok(target) => {
                    filemar_core::paths::normalize(&link.parent().map_or(target.clone(), |d| d.join(&target)))
                }
                Err(e) => return send(Async::Error(e.to_string())),
            };
            let (Some(folder), Some(name)) = (target.parent(), target.file_name()) else {
                // A link to a root: show the root itself.
                return send(Async::OpenFolder(target, false));
            };
            if std::fs::symlink_metadata(&target).is_err() {
                let shown = target.to_string_lossy().into_owned();
                return send(Async::Error(filemar_core::tf!("The link target “{}” does not exist.", shown)));
            }
            send(Async::ShowItem(folder.to_path_buf(), name.to_string_lossy().into_owned()));
        });
    }

    /// Creates a shortcut to each selected item in the shown folder (Windows: "name - Shortcut.lnk"; elsewhere a
    /// symbolic link "Link to name") on a worker; the watcher shows them.
    pub fn create_shortcuts(&mut self) {
        let targets = self.selected_paths();
        if targets.is_empty() || !self.accepts_new_items() {
            return;
        }
        let (platform, dir, send) = (self.platform, self.folder.clone(), self.sender());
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
                    return send(Async::Error(filemar_core::tf!("Cannot create a shortcut to “{}”: {}", name, e)));
                }
            }
        });
    }

    /// Full paths of the selected folders, in view order.
    pub fn selected_folder_paths(&self) -> Vec<PathBuf> {
        self.sel
            .in_order(&self.view)
            .filter(|&i| self.listing.item(i as usize).is_dir())
            // A container its plugin activates is opened by the plugin, not entered.
            .filter(|&i| !self.node_can(i as usize, filemar_plugin_api::abi::CAN_ACTIVATE))
            .map(|i| self.item_path(i as usize))
            .collect()
    }

    /// Opens the system's terminal in the selected folder, or in the shown one.
    pub fn open_terminal(&self) {
        let dir = match self.selected_folder_paths().as_slice() {
            [one] => one.clone(),
            _ => self.folder.clone(),
        };
        let (platform, send) = (self.platform, self.sender());
        let _ = std::thread::Builder::new().name("open-terminal".into()).spawn(move || {
            if let Err(e) = platform.open_terminal(&dir) {
                send(Async::Error(filemar_core::tf!("Cannot open a terminal: {}", e)));
            }
        });
    }
}

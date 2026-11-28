//! "Open file location" (search results), "Open link target", "Create shortcut" and "Open in terminal" of the
//! list.

use super::FileList;
use super::receive::Async;

use filemar_fs::path::unique_name;
use gpui::Context;
use std::path::PathBuf;

impl FileList {
    /// One search result is selected: its folder can be shown with it selected.
    pub(crate) fn can_open_location(&self) -> bool {
        (self.search_scope().is_some() && self.selected_count() == 1) || self.picked_items().len() == 1
    }

    /// Shows the folder of the selected search result with the item selected.
    pub(crate) fn open_file_location(&mut self, cx: &mut Context<Self>) {
        if self.has_picked() {
            return self.open_picked_location(cx);
        }
        let Some(i) = self.core.sel.in_order(self.core.view()).next() else { return };
        let (folder, name) = (self.item_folder(i), self.core.listing.name(i).to_owned());
        self.navigate(folder, cx);
        self.reselect = Some(vec![name]);
    }

    /// The folder was opened from outside in this tab: shows it unfiltered (reading it again) and selects `select`
    /// once it is read.
    pub(crate) fn show_from_outside(&mut self, folder: PathBuf, select: Option<String>, cx: &mut Context<Self>) {
        if self.search.is_some() || folder != self.core.folder() {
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
    pub(crate) fn selected_link(&self) -> bool {
        let mut selected = self.core.sel.in_order(self.core.view());
        matches!((selected.next(), selected.next()), (Some(i), None) if self.core.listing.item(i).is_link())
    }

    /// Shows the selected link's target in its folder, selected (resolved on a worker; a relative target is
    /// relative to the link's folder).
    pub(crate) fn open_link_target(&self) {
        let Some(i) = self.core.sel.in_order(self.core.view()).next() else { return };
        let (link, send) = (self.item_path(i), self.sender());
        let _ = std::thread::Builder::new().name("link-target".into()).spawn(move || {
            let target = match std::fs::read_link(&link) {
                Ok(target) => filemar_fs::path::normalize(&link.parent().map_or(target.clone(), |d| d.join(&target))),
                Err(e) => return send(Async::Error(e.to_string())),
            };
            let (Some(folder), Some(name)) = (target.parent(), target.file_name()) else {
                // A link to a root: show the root itself.
                return send(Async::OpenFolder(target, false));
            };
            if std::fs::symlink_metadata(&target).is_err() {
                let shown = target.to_string_lossy().into_owned();
                return send(Async::Error(filemar_i18n::tf!("list.link_target_does_not", shown)));
            }
            send(Async::ShowItem(folder.to_path_buf(), name.to_string_lossy().into_owned()));
        });
    }

    /// Creates a shortcut to each selected item in the shown folder (Windows: "name - Shortcut.lnk"; elsewhere a
    /// symbolic link "Link to name") on a worker; the watcher shows them.
    pub(crate) fn create_shortcuts(&mut self) {
        let targets = self.selected_paths();
        let Some(dir) = self.core.place().local_folder().filter(|_| !targets.is_empty()).cloned() else { return };
        let (platform, send) = (filemar_platform::current(), self.sender());
        let lnk = platform.capabilities().shell_links;
        let _ = std::thread::Builder::new().name("create-link".into()).spawn(move || {
            for target in targets {
                let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let free: PathBuf = if lnk {
                    unique_name(&dir, filemar_i18n::tf!("common.shortcut_lnk", name), false, None)
                } else {
                    unique_name(&dir, filemar_i18n::tf!("common.link_to", name), target.is_dir(), None)
                };
                let link = dir.join(free.file_name().unwrap_or_default());
                if let Err(e) = platform.items().create_link(&target, &link) {
                    return send(Async::Error(filemar_i18n::tf!("common.cannot_create_shortcut", name, e)));
                }
            }
        });
    }

    /// Full paths of the selected folders in view order (in the landscape, else of the picked scanned folders).
    pub(crate) fn selected_folder_paths(&self) -> Vec<PathBuf> {
        if self.has_picked() {
            return self.picked_items().into_iter().filter(|(_, folder)| *folder).map(|(path, _)| path).collect();
        }
        let own = self.core.sel.in_order(self.core.view()).filter(|&i| self.core.listing.item(i).is_dir());
        let deep = self.core.deep.items().into_iter().filter(|(_, dir)| *dir).map(|(p, _)| p);
        own.map(|i| self.item_path(i)).chain(deep).collect()
    }

    /// Opens the system's terminal in the selected folder, or in the shown one.
    pub(crate) fn open_terminal(&self) {
        let dir = match self.selected_folder_paths().as_slice() {
            [one] => one.clone(),
            _ => self.core.folder().to_path_buf(),
        };
        let (platform, send) = (filemar_platform::current(), self.sender());
        let _ = std::thread::Builder::new().name("open-terminal".into()).spawn(move || {
            let opened = crate::archive::require_local(&dir).and_then(|dir| platform.launcher().open_terminal(&dir));
            if let Err(e) = opened {
                send(Async::Error(filemar_i18n::tf!("common.cannot_open_terminal", e)));
            }
        });
    }
}

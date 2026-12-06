//! "Open file location" (search results), "Open link target", "Create shortcut" and "Open in terminal" of the
//! list.

use super::FileList;
use super::receive::Async;
use crate::action_error::Action;
use crate::list::view_states::ViewStates;

use filemar_fs::path::{Item, LocalPath, NameShape, Place, unique_name};
use gpui::Context;
use std::ffi::OsString;
use std::path::PathBuf;

impl FileList {
    /// One search result is selected: its folder can be shown with it selected.
    pub(in crate::list) fn can_open_location(&self, views: &ViewStates) -> bool {
        (self.search_scope().is_some() && self.selected_count() == 1)
            || (self.has_view_targets(views) && self.targets(views).len() == 1)
    }

    /// Shows the folder of the selected search result with the item selected.
    pub(in crate::list) fn open_file_location(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        if self.has_view_targets(views) {
            return self.open_view_target_location(views, cx);
        }
        let Some(i) = self.core.sel().in_order(self.core.shown().view()).next() else { return };
        let (folder, name) = (self.item_folder(i), self.core.listing().os_name(i).to_os_string());
        self.navigate_path(views, &folder, cx);
        self.browsing.reselect(vec![name]);
    }

    /// The folder was opened from outside in this tab: shows it unfiltered (reading it again) and selects `select`
    /// once it is read.
    pub(in crate::list) fn show_from_outside(
        &mut self,
        views: &mut ViewStates,
        folder: Place,
        select: Option<OsString>,
        cx: &mut Context<Self>,
    ) {
        if self.finding.in_search() || self.core.place() != Some(&folder) {
            self.navigate(views, folder, cx);
        } else {
            self.finding.reset();
            self.rebuild_view();
            self.refresh(cx);
        }
        if let Some(name) = select {
            self.browsing.reselect(vec![name]);
        }
    }

    /// Exactly one item is selected and it is a symbolic link or junction.
    pub(crate) fn selected_link(&self) -> bool {
        let mut selected = self.core.sel().in_order(self.core.shown().view());
        matches!((selected.next(), selected.next()), (Some(i), None) if self.core.listing().item(i).is_link())
    }

    /// Shows the selected link's target in its folder, selected (resolved on a worker; a relative target is
    /// relative to the link's folder).
    pub(crate) fn open_link_target(&self) {
        let Some(i) = self.core.sel().in_order(self.core.shown().view()).next() else { return };
        let (link, send) = (self.item_path(i), self.sender());
        filemar_ui_base::worker::detach("link-target", move || {
            let target = match std::fs::read_link(&link) {
                Ok(target) => filemar_fs::path::normalize(&link.parent().map_or(target.clone(), |d| d.join(&target))),
                Err(e) => return send(Async::failed(Action::Open(link).failed(e))),
            };
            let (Some(folder), Some(name)) = (target.parent(), target.file_name()) else {
                // A link to a root: show the root itself.
                return send(Async::OpenFolder(LocalPath::from_system(target), false));
            };
            if std::fs::symlink_metadata(&target).is_err() {
                return send(Async::failed(TargetMissing(target)));
            }
            send(Async::ShowItem(LocalPath::from_system(folder), name.to_os_string()));
        });
    }

    /// Creates a shortcut to each target in the shown folder (Windows: "name - Shortcut.lnk"; elsewhere a
    /// symbolic link "Link to name") on a worker; the watcher shows them.
    pub(in crate::list) fn create_shortcuts(&mut self, views: &mut ViewStates) {
        let targets = self.targets(views).items;
        let Some(dir) = self.core.local_folder().filter(|_| !targets.is_empty()).cloned() else { return };
        let (platform, send) = (filemar_platform::current(), self.sender());
        let lnk = platform.capabilities().shell_links;
        filemar_ui_base::worker::spawn("create-link", move || {
            for target in targets {
                let name = target.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let free: PathBuf = if lnk {
                    unique_name(&dir, filemar_i18n::tf!("common.shortcut_lnk", name), NameShape::File, None)
                } else {
                    unique_name(&dir, filemar_i18n::tf!("common.link_to", name), target.name_shape(), None)
                };
                let link = dir.join(free.file_name().unwrap_or_default());
                if let Err(e) = platform.items().create_link(&target.path, &link) {
                    return send(Async::failed(Action::CreateShortcut(name).failed(e)));
                }
            }
        });
    }

    /// Full paths of the selected folders in view order (in the landscape, else of the picked scanned folders).
    pub(in crate::list) fn selected_folder_paths(&self, views: &ViewStates) -> Vec<PathBuf> {
        if self.has_view_targets(views) {
            return self.targets(views).folder_paths();
        }
        let own = self.core.sel().in_order(self.core.shown().view()).filter(|&i| self.core.listing().item(i).is_dir());
        let deep = self.core.deep().items().into_iter().filter(Item::is_folder).map(|i| i.path);
        own.map(|i| self.item_path(i)).chain(deep).collect()
    }

    /// Opens the system's terminal in the selected folder, or in the shown one.
    pub(in crate::list) fn open_terminal(&self, views: &ViewStates) {
        let dir = match self.selected_folder_paths(views).as_slice() {
            [one] => one.clone(),
            _ => self.core.folder().to_path_buf(),
        };
        let (platform, send) = (filemar_platform::current(), self.sender());
        filemar_ui_base::worker::spawn("open-terminal", move || {
            let opened = crate::archive::require_local(&dir).and_then(|dir| platform.launcher().open_terminal(&dir));
            if let Err(e) = opened {
                send(Async::failed(Action::OpenTerminal.failed(e)));
            }
        });
    }
}

/// The selected link's target (its resolved path) is not there.
#[derive(Debug)]
struct TargetMissing(PathBuf);

impl std::fmt::Display for TargetMissing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&filemar_i18n::tf!("list.link_target_does_not", self.0.display()))
    }
}

impl std::error::Error for TargetMissing {}

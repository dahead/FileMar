//! What plugins show in the list (API 0.2, `docs/plugins.md`): the marks of the shown folder's items (column cells,
//! name colors) and the status bar texts, read from the plugins' folder data at the start of a paint (only when it
//! changed); icons of drives in This PC; and the folder events that make plugins send that data.

use super::FileList;
use crate::icons::Icon;
use crate::plugins::folders::FolderMarks;
use crate::shared::Shared;
use filemar_core::virtual_folder;
use gpui::{App, Rgba};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct PluginView {
    /// The plugins' data of the shown folder.
    pub marks: Option<Arc<FolderMarks>>,
    /// What `marks` and `drive_icons` were read for: folder data and view generations, folder, item count.
    read: Option<(u64, u64, PathBuf, usize)>,
    /// This PC: plugin icons of the drives, by item name.
    pub drive_icons: Vec<(String, Icon)>,
}

impl FileList {
    /// Reads the plugins' data of the shown folder again if it changed (start of a paint).
    pub(super) fn sync_plugins(&mut self, cx: &App) {
        let plugins = &Shared::get(cx).plugins;
        let (folders, view) = (plugins.folders.generation, plugins.view.generation);
        let fresh = self.plugins.read.as_ref().is_some_and(|(f, v, folder, len)| {
            *f == folders && *v == view && *folder == self.folder && *len == self.listing.len()
        });
        if fresh {
            return;
        }
        self.plugins.marks = plugins.folders.get(&self.folder);
        self.plugins.drive_icons.clear();
        if virtual_folder::is_this_pc(&self.folder) {
            for i in 0..self.listing.len() {
                let name = self.listing.name(i);
                let kind = Shared::get(cx).drive_kind(&self.folder.join(name));
                if let Some(icon) = kind.and_then(|k| plugins.view.drive_icon(k)) {
                    self.plugins.drive_icons.push((name.to_owned(), icon.clone()));
                }
            }
        }
        self.plugins.read = Some((folders, view, self.folder.clone(), self.listing.len()));
    }

    /// Tells the plugins that subscribed to folder events about the shown folder (`reason`: `FOLDER_*`). Not for
    /// virtual folders, archives and search results.
    pub(super) fn notify_plugins(&self, reason: u32, cx: &App) {
        if let Some(folder) = self.plugin_folder() {
            Shared::get(cx).plugins.folder_event(folder, reason);
        }
    }

    /// The shown folder, if plugins get events about it.
    pub fn plugin_folder(&self) -> Option<&std::path::Path> {
        let f = &self.folder;
        let skip = f.as_os_str().is_empty()
            || self.search.is_some()
            || virtual_folder::is_virtual(f)
            || crate::archive::in_archive(f);
        (!skip).then_some(f.as_path())
    }

    /// The color a plugin gives `item`'s name, if any.
    pub(super) fn plugin_name_color(&self, item: u32) -> Option<Rgba> {
        let marks = self.plugins.marks.as_ref()?;
        marks.name_color(self.listing.name(item as usize), self.palette.dark)
    }

    /// A plugin's icon for the drive `item` in This PC.
    pub(super) fn plugin_drive_icon(&self, item: u32) -> Option<&Icon> {
        let name = self.listing.name(item as usize);
        self.plugins.drive_icons.iter().find(|(n, _)| n == name).map(|(_, icon)| icon)
    }

    /// Appends the plugins' status bar texts of the shown folder. Read from the plugins' data directly (not from
    /// the copy the last paint took): the status bar is built before the list paints.
    pub fn plugin_statuses(&self, text: &mut String, cx: &App) {
        let Some(marks) = Shared::get(cx).plugins.folders.get(&self.folder) else { return };
        for status in marks.statuses() {
            text.push_str("  ·  ");
            text.push_str(status);
        }
    }
}

/// The `FOLDER_*` reasons of [`FileList::notify_plugins`], for the call sites in the other modules.
pub(super) use filemar_plugin_api::abi::{FOLDER_CHANGED, FOLDER_REFRESHED, FOLDER_SHOWN};

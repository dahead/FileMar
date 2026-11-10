//! What plugins show in the list (`docs/plugins.md`): the marks of the shown folder's items (column cells, name
//! colors, icons, overlays) and the status bar texts, read from the plugins' folder data at the start of a paint
//! (only when it changed); icons of drives in This PC; the folder events that make plugins send that data; and
//! the list's state for a plugin's query.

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
    /// Sorting, grouping and filtering by plugins' columns.
    pub order: super::plugin_order::PluginOrder,
}

impl FileList {
    /// Reads the plugins' data of the shown folder again if it changed (start of a paint).
    pub(super) fn sync_plugins(&mut self, cx: &App) {
        let plugins = &Shared::get(cx).plugins;
        let (folders, view) = (plugins.folders.generation, plugins.view.generation);
        let fresh = self.plugins.read.as_ref().is_some_and(|(f, v, folder, len)| {
            *f == folders && *v == view && *folder == self.folder && *len == self.listing.len()
        });
        if fresh && !self.plugins.order.dirty {
            return;
        }
        let marks = plugins.folders.get(&self.folder);
        let new_marks = !same_marks(&marks, &self.plugins.marks);
        self.plugins.marks = marks;
        let group_key = std::mem::take(&mut self.group_by_plugin);
        let reorder = self.resolve_plugin_order(&plugins.view, &group_key);
        self.group_by_plugin = group_key;
        if reorder || (new_marks && self.ordered_by_plugins()) {
            self.resort();
        }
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
        marks.name_color(&self.plugin_key(item), self.palette.dark)
    }

    /// The icon and the overlay plugins give `item` (cheap when no plugin gives any in this folder).
    pub(super) fn plugin_icons(&self, item: u32) -> (Option<Icon>, Option<Icon>) {
        match self.plugins.marks.as_ref().filter(|m| m.has_icons()) {
            Some(marks) => {
                let (icon, overlay) = marks.icons(&self.plugin_key(item));
                (icon.cloned(), overlay.cloned())
            }
            None => (None, None),
        }
    }

    /// A plugin's icon for the drive `item` in This PC.
    pub(super) fn plugin_drive_icon(&self, item: u32) -> Option<&Icon> {
        let name = self.listing.name(item as usize);
        self.plugins.drive_icons.iter().find(|(n, _)| n == name).map(|(_, icon)| icon)
    }

    /// Appends the plugins' status bar texts of the shown folder. Read from the plugins' data directly (not from
    /// the copy the last paint took): the status bar is built before the list paints.
    pub fn plugin_statuses(&self, text: &mut String, cx: &App) {
        if !self.virtual_status.is_empty() && self.in_plugin_folder() {
            text.push_str("  ·  ");
            text.push_str(&self.virtual_status);
        }
        let Some(marks) = Shared::get(cx).plugins.folders.get(&self.folder) else { return };
        for status in marks.statuses() {
            text.push_str("  ·  ");
            text.push_str(status);
        }
    }
}

impl FileList {
    /// The list's state for a plugin (window and tab are the caller's): the shown items in view order, the
    /// selection as indexes into them, the focused item.
    pub fn plugin_list_info(&self) -> filemar_plugin_host::client::ListInfo {
        use filemar_core::listing::{ATTR_HIDDEN, ATTR_READONLY, ATTR_SYSTEM};
        use filemar_plugin_api::abi::{ITEM_DIRECTORY, ITEM_HIDDEN, ITEM_LINK, ITEM_READONLY, ITEM_SYSTEM};
        let mut items = Vec::with_capacity(self.view.len());
        let (mut selected, mut focused) = (Vec::new(), None);
        for (row, &i) in self.view.iter().enumerate() {
            let it = self.listing.item(i as usize);
            let flag = |on: bool, f: u32| if on { f } else { 0 };
            let flags = flag(it.is_dir(), ITEM_DIRECTORY)
                | flag(it.is_link(), ITEM_LINK)
                | flag(it.attrs & ATTR_HIDDEN != 0, ITEM_HIDDEN)
                | flag(it.attrs & ATTR_READONLY != 0, ITEM_READONLY)
                | flag(it.attrs & ATTR_SYSTEM != 0, ITEM_SYSTEM);
            items.push(filemar_plugin_host::client::Item {
                name: self.listing.name(i as usize).to_owned(),
                // Filled by work package 5 (`docs/plugin-api-0.5-plan.md`).
                path: String::new(),
                group: String::new(),
                size: it.size,
                modified: it.modified,
                created: it.created,
                flags,
            });
            let row = u32::try_from(row).unwrap_or(u32::MAX);
            if self.sel.is_selected(i) {
                selected.push(row);
            }
            if self.sel.cursor == Some(i) {
                focused = Some(row);
            }
        }
        filemar_plugin_host::client::ListInfo {
            folder: self.folder.to_string_lossy().into_owned(),
            items,
            selected,
            focused,
            ..Default::default()
        }
    }

    /// Selects the items named `names` (the others are deselected) and focuses `focus` (else the first); returns
    /// how many matched.
    pub fn select_names(&mut self, names: &[String], focus: Option<&str>, cx: &mut gpui::Context<Self>) -> u64 {
        self.sel.clear();
        let (mut first, mut focused, mut matched) = (None, None, 0);
        for &i in &self.view {
            let name = self.listing.name(i as usize);
            if names.iter().any(|n| n == name) {
                self.sel.set(i, true);
                first.get_or_insert(i);
                matched += 1;
            }
            if focus == Some(name) {
                focused = Some(i);
            }
        }
        let cursor = focused.or(first);
        (self.sel.cursor, self.sel.anchor, self.scroll.to_item) = (cursor, cursor, cursor);
        cx.notify();
        matched
    }

    /// Changes with every change of the selection or the folder (plugins hear about selection changes).
    pub fn selection_key(&self) -> (u64, &std::path::Path) {
        (self.sel.version, &self.folder)
    }
}

/// Whether two reads of a folder's plugin data are the same data.
fn same_marks(a: &Option<Arc<FolderMarks>>, b: &Option<Arc<FolderMarks>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

/// The `FOLDER_*` reasons of [`FileList::notify_plugins`], for the call sites in the other modules.
pub(super) use filemar_plugin_api::abi::{FOLDER_CHANGED, FOLDER_REFRESHED, FOLDER_SHOWN};

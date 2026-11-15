//! What plugins show in the list (`docs/plugins.md`): the marks of the shown folder's items (column cells, name
//! colors, icons, overlays) and the status bar texts, read from the plugins' folder data at the start of a paint
//! (only when it changed); icons of drives in This PC; the folder events that make plugins send that data; and
//! selecting by name for a plugin.

use super::FileList;
use crate::icons::IconSet;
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
    pub drive_icons: Vec<(String, IconSet)>,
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

    /// Tells the plugins that subscribed to folder events about the shown folder (`reason`: `FOLDER_*`; `changed`:
    /// what changed, for `FOLDER_CHANGED`), through the one collector of folder events (`plugins/folder_events.rs`).
    /// Not for virtual folders, archives and search results.
    pub(super) fn notify_plugins(&self, reason: u32, changed: impl FnOnce() -> Changed, cx: &mut App) {
        if let Some(folder) = self.plugin_folder() {
            crate::plugins::folder_events::event(folder, reason, changed, cx);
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

    /// The color a plugin tints `item`'s row with, if any (cheap when no mark in this folder tints rows).
    pub(super) fn plugin_row_tint(&self, item: u32) -> Option<Rgba> {
        let marks = self.plugins.marks.as_ref().filter(|m| m.has_tints())?;
        marks.row_tint(&self.plugin_key(item), self.palette.dark)
    }

    /// The icon and the overlay plugins give `item` (cheap when no plugin gives any in this folder).
    pub(super) fn plugin_icons(&self, item: u32) -> (Option<&IconSet>, Option<&IconSet>) {
        match self.plugins.marks.as_ref().filter(|m| m.has_icons()) {
            Some(marks) => marks.icons(&self.plugin_key(item)),
            None => (None, None),
        }
    }

    /// A plugin's icon for the drive `item` in This PC.
    pub(super) fn plugin_drive_icon(&self, item: u32) -> Option<&IconSet> {
        let name = self.listing.name(item as usize);
        self.plugins.drive_icons.iter().find(|(n, _)| n == name).map(|(_, icon)| icon)
    }

    /// Appends the plugins' status bar texts of the shown folder. Read from the plugins' data directly (not from
    /// the copy the last paint took): the status bar is built before the list paints.
    pub fn plugin_statuses(&self, text: &mut String, cx: &App) {
        if !self.virtual_status().is_empty() && self.in_vfs_level() {
            text.push_str("  ·  ");
            text.push_str(self.virtual_status());
        }
        // How far the plugin is with reading the shown level.
        if let Some(progress) = self.vfolder.progress.as_ref().filter(|_| self.loader.is_some()) {
            text.push_str("  ·  ");
            if progress.fraction >= 0.0 {
                text.push_str(&format!("{} %", (progress.fraction * 100.0).floor() as u32));
            } else if progress.total > 0 {
                text.push_str(&filemar_core::tf!("{} of {}", progress.done, progress.total));
            } else {
                text.push_str(filemar_core::i18n::t("Loading …"));
            }
            if !progress.item.is_empty() {
                text.push_str("  ");
                text.push_str(&progress.item);
            }
        }
        let Some(marks) = Shared::get(cx).plugins.folders.get(&self.folder) else { return };
        for status in marks.statuses() {
            text.push_str("  ·  ");
            text.push_str(status);
        }
    }
}

impl FileList {
    /// Each shown item's name, whether a plugin tints its row and its cell text in `plugin`'s `column` (self-test);
    /// with `only` just the rows of that name, so polling one row does not copy a 100k list.
    pub fn bench_plugin_rows(
        &self,
        plugin: &str,
        column: &str,
        only: Option<&str>,
    ) -> Vec<(String, bool, Option<String>)> {
        let row = |i: u32| {
            let cell = self.bench_cell(plugin, column, i).map(|c| c.into_owned());
            (self.display_name(i as usize).to_owned(), self.plugin_row_tint(i).is_some(), cell)
        };
        let wanted = |i: &&u32| only.is_none_or(|name| self.display_name(**i as usize) == name);
        self.view.iter().filter(wanted).map(|&i| row(i)).collect()
    }

    /// How many shown rows have `value` in the plugin's cell `column` – counted without copying the rows.
    pub fn bench_plugin_cells(&self, plugin: &str, column: &str, value: &str) -> usize {
        self.view.iter().filter(|&&i| self.bench_cell(plugin, column, i).is_some_and(|c| c == value)).count()
    }

    /// The text of item `i` in the column of `plugin`'s field `column`: its node's value, else the value the
    /// plugin gave the item in its folder data.
    fn bench_cell(&self, plugin: &str, column: &str, i: u32) -> Option<std::borrow::Cow<'_, str>> {
        use filemar_plugin_host::client::Value;
        match self.node_value(plugin, column, i as usize) {
            Some(Value::Text(text)) => return Some(text.into()),
            Some(Value::Number(number)) => return Some(number.to_string().into()),
            _ => {}
        }
        let marks = self.plugins.marks.as_ref()?;
        marks.cell(plugin, column, &self.plugin_key(i)).map(|c| c.to_string().into())
    }

    /// Changes with every change of the selection, the focused item or the shown folder (plugins hear about
    /// selection changes; compared every frame, so it is cheap).
    pub fn selection_key(&self) -> (u64, Option<u32>, u64) {
        (self.sel.version, self.sel.cursor, self.load_generation)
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
pub(super) use crate::plugins::folder_events::Changed;
pub(super) use filemar_plugin_api::abi::{FOLDER_CHANGED, FOLDER_REFRESHED, FOLDER_SHOWN};

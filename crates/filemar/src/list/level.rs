//! What a list keeps of a plugin's virtual folder: its entries by item index ([`EntryList`], texts in one arena)
//! and what the plugin answered about the level (status, address, title, columns, preselection, message). One model
//! for both kinds: a virtual file system's level (API 0.9) and the path lists of API 0.4–0.8, whose paths become
//! entries with real paths when they are read.

use super::FileList;
use filemar_core::virtual_folder;
use filemar_plugin_host::client::{EntryExtra, EntryList, Span};
use std::path::{Path, PathBuf};

/// What the plugin answered about a level besides its entries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LevelHead {
    /// The status bar text.
    pub status: String,
    /// Ids (paths for API 0.4–0.8) to select once shown.
    pub selected: Vec<String>,
    pub address: String,
    pub title: String,
    /// The shown columns of a virtual file system's level (`name`, …, `plugin:<id>`).
    pub columns: Vec<String>,
    /// A message instead of entries, and the id of the plugin's command shown as its button.
    pub message: Option<(String, String)>,
}

/// A batch of a read: its entries (in the order of the listing batch they come with) and, from the first answer,
/// the head.
#[derive(Debug, Default)]
pub struct LevelBatch {
    pub entries: EntryList,
    pub head: Option<LevelHead>,
}

/// The entries of the shown plugin folder.
#[derive(Clone, Debug, Default)]
pub struct Level {
    pub entries: EntryList,
    pub head: LevelHead,
}

impl Level {
    /// Takes a batch: appended to a streamed read, or replacing everything (`replace`: a complete reload).
    pub fn take(&mut self, batch: LevelBatch, replace: bool) {
        if replace {
            self.entries = batch.entries;
        } else {
            self.entries.append(batch.entries);
        }
        match batch.head {
            // A message that ends a read after entries came keeps what the level's first answer said.
            Some(head) if head.message.is_some() && !self.entries.is_empty() => self.head.message = head.message,
            Some(head) => self.head = head,
            None => {}
        }
    }

    pub fn heap_bytes(&self) -> usize {
        self.entries.heap_bytes()
    }
}

impl FileList {
    /// The list shows a level of a virtual file system (API 0.9).
    pub fn in_vfs_level(&self) -> bool {
        virtual_folder::vfs_level(&self.folder).is_some()
    }

    /// The real path of item `i` (only while a plugin's virtual folder is shown and the entry has one).
    pub(super) fn real_path(&self, i: usize) -> Option<&Path> {
        if i >= self.level.entries.len() || !self.in_plugin_folder() {
            return None;
        }
        Some(self.level.entries.real_path(i)).filter(|p| !p.is_empty()).map(Path::new)
    }

    /// The id of entry `i` of a virtual file system's level.
    pub(super) fn entry_id(&self, i: usize) -> Option<&str> {
        (i < self.level.entries.len() && self.in_vfs_level()).then(|| self.level.entries.id(i))
    }

    /// The path of entry `i` without a real path: its level's path with its id appended.
    pub(super) fn entry_path(&self, i: usize) -> Option<PathBuf> {
        let id = self.entry_id(i)?;
        Some(PathBuf::from(filemar_core::chain::child(self.folder.to_str()?, id)))
    }

    /// Whether item `i` is an entry of a virtual file system with nothing on the disk behind it: commands that
    /// touch the disk are off for it.
    pub fn is_virtual_entry(&self, i: usize) -> bool {
        self.entry_id(i).is_some() && self.real_path(i).is_none()
    }

    /// The cell of the plugin's own column `column` (its id) of entry `i` in a virtual file system's level: the
    /// answer's cells follow the plugin columns it lists, in that order. `None` outside such a level.
    pub(super) fn entry_cell(&self, plugin: &str, column: &str, i: usize) -> Option<&str> {
        virtual_folder::vfs_level(&self.folder).filter(|l| l.plugin == plugin)?;
        let prefix = filemar_plugin_api::abi::COLUMN_PLUGIN_PREFIX;
        let index =
            self.level.head.columns.iter().filter_map(|c| c.strip_prefix(prefix)).position(|id| id == column)?;
        (i < self.level.entries.len()).then(|| self.level.entries.cell(i, index))
    }

    /// The Type column's text the plugin gave entry `i`, if any.
    pub(super) fn entry_type_name(&self, i: usize) -> Option<&str> {
        self.entry_text(i, |x| x.type_name)
    }

    /// The tooltip the plugin gave entry `i`, if any.
    pub fn entry_tooltip(&self, i: usize) -> Option<&str> {
        self.entry_text(i, |x| x.tooltip)
    }

    /// The id of the registered icon the plugin gave entry `i`, if any.
    pub(super) fn entry_icon(&self, i: usize) -> Option<&str> {
        self.entry_text(i, |x| x.icon)
    }

    fn entry_text(&self, i: usize, field: impl Fn(&EntryExtra) -> Span) -> Option<&str> {
        if i >= self.level.entries.len() || !self.in_plugin_folder() {
            return None;
        }
        Some(self.level.entries.extra_text(i, field)).filter(|t| !t.is_empty())
    }

    /// The status bar text the plugin gave the shown folder.
    pub(super) fn virtual_status(&self) -> &str {
        if self.in_plugin_folder() { &self.level.head.status } else { "" }
    }
}

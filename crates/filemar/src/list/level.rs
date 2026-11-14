//! What a list keeps of a plugin's virtual folder: its entries by item index ([`EntryList`], texts in one arena)
//! and what the list shows of the level besides them (status, columns, preselection, message). One model for both
//! kinds: a virtual file system's level (API 0.9), whose head comes from its description and its profile
//! ([`crate::plugins::vfs`]), and the path lists of API 0.4–0.8, whose paths become entries with real paths when
//! they are read.

use super::FileList;
use filemar_core::virtual_folder;
use filemar_plugin_host::client::EntryList;
use gpui::Context;
use std::path::{Path, PathBuf};

/// What a list shows of a level besides its entries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LevelHead {
    /// The status bar text.
    pub status: String,
    /// Paths of the entries to select once shown (an entry of a virtual file system by its address).
    pub selected: Vec<String>,
    /// The shown columns of a virtual file system's level, from its profile (`name`, …, `plugin:<id>`).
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

/// Hands a changed description (of the level `path`; `None`: a changed profile, any level) to every list, which
/// then selects the entries with the addresses `selected` (none: its selection stays).
pub fn described(path: Option<&str>, selected: &[String], cx: &mut gpui::App) {
    let handles: Vec<_> = crate::windows::Windows::get(cx).list.iter().map(|w| w.handle).collect();
    for handle in handles {
        let _ = handle.update(cx, |root, _, cx| {
            for list in root.lists() {
                list.update(cx, |l, cx| l.level_described(path, selected, cx));
            }
        });
    }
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

    /// The address of entry `i` of a virtual file system's level: the level's path, the entry's chain and its id.
    pub(super) fn entry_path(&self, i: usize) -> Option<PathBuf> {
        let id = self.entry_id(i)?;
        let mut path = self.folder.to_str()?.to_owned();
        for segment in self.level.entries.chain(i) {
            filemar_core::chain::push(&mut path, segment);
        }
        filemar_core::chain::push(&mut path, id);
        Some(PathBuf::from(path))
    }

    /// Text of the "Folder" column of entry `i` of a virtual file system's level: its chain joined by the
    /// folder's separator (empty for an entry that lies in the level). False when the entry has no chain.
    pub(super) fn entry_folder(&self, i: usize, separator: &str, out: &mut String) -> bool {
        if i >= self.level.entries.len() || !self.in_vfs_level() || !self.level.entries.has_chain(i) {
            return false;
        }
        for (n, segment) in self.level.entries.chain(i).enumerate() {
            if n > 0 {
                out.push_str(separator);
            }
            out.push_str(segment);
        }
        true
    }

    /// The shown level's description or profile changed: the status text and the columns follow.
    pub fn level_described(&mut self, path: Option<&str>, selected: &[String], cx: &mut Context<Self>) {
        let shown = self.folder.to_str();
        if !self.in_vfs_level() || path.is_some_and(|p| Some(p) != shown) {
            return;
        }
        let described = shown.and_then(crate::plugins::vfs::levels::get).unwrap_or_default();
        let profile = crate::plugins::vfs::profiles::of_level_named(&self.folder, &described.profile);
        self.level.head.status = described.status;
        self.level.head.columns = profile.map(|p| p.columns.clone()).unwrap_or_default();
        if !selected.is_empty() {
            self.vfolder.reselect = Some(selected.to_vec());
            // A read in progress selects them when it is done.
            if self.loader.is_none() {
                self.apply_plugin_reselect();
            }
        }
        cx.notify();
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

    /// The id of the registered icon the plugin gave entry `i`, if any.
    pub(super) fn entry_icon(&self, i: usize) -> Option<&str> {
        if i >= self.level.entries.len() || !self.in_plugin_folder() {
            return None;
        }
        Some(self.level.entries.icon(i)).filter(|t| !t.is_empty())
    }

    /// The status bar text the plugin gave the shown folder.
    pub(super) fn virtual_status(&self) -> &str {
        if self.in_plugin_folder() { &self.level.head.status } else { "" }
    }
}

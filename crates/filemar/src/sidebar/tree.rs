//! The folder tree of the navigation pane (Explorer): every folder row can be expanded to show its subfolders as
//! indented rows, which expand the same way. Subfolders are read on a worker ([`read_subfolders`]) and cached per
//! folder; expanding a folder again shows the cached ones at once and reads them anew. A row whose folder has no
//! subfolders loses its expander once that is known. The expanded folders are watched ([`Tree::watched`],
//! `crate::watch`): what changes in one is merged into its rows ([`Tree::folder_changed`]), so a created, renamed
//! or deleted subfolder shows without expanding again.

use super::row::{Row, RowKind};
use crate::watch::Changed;
use filemar_core::navigation::SidebarSection as Section;
use filemar_fs::listing::{Attr, DirReader, ItemMeta};
use filemar_fs::path::LocalPath;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::PathBuf;

/// Subfolders shown per folder; a larger folder ends with a row that opens it in the list.
pub(super) const MAX_CHILDREN: usize = 500;

/// Deepest level a tree row can have (the indent is a `u8`, and deeper trees do not fit the pane anyway).
const MAX_DEPTH: u8 = 32;

/// An expanded row: a folder can stand in several sections and expands in each on its own.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct TreeKey {
    section: Section,
    folder: LocalPath,
}

/// What is known of a folder's subfolders.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Subfolders {
    /// They are read for the first time.
    Reading,
    /// Their names, sorted.
    Known(Vec<OsString>),
}

/// The number of a batch of reads ([`Tree::take_wanted`]): a later batch has a larger one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ReadBatch(u64);

#[derive(Default)]
pub(crate) struct Tree {
    expanded: HashSet<TreeKey>,
    children: HashMap<LocalPath, Subfolders>,
    /// Folders to read (taken by the window, which starts the workers).
    wanted: Vec<Wanted>,
    /// The last batch of reads taken ([`Tree::take_wanted`]).
    batch: ReadBatch,
    /// Folders being read, with the batch of their newest read: only that one's result is applied, so an older
    /// read that ends last cannot bring back a deleted subfolder or drop a new one.
    reading: HashMap<LocalPath, ReadBatch>,
    /// Bumped when the set of expanded folders changes: the window watches them.
    expanded_version: u64,
    /// Bumped on every change, so the pane rebuilds its rows.
    version: u64,
    /// Whether hidden folders were included when the subfolders were read.
    hidden: bool,
}

/// How much of a folder is read.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ReadScope {
    /// The whole folder.
    All,
    /// Only the entries `changed`, merged into the subfolders `known` so far.
    Changed { changed: Vec<OsString>, known: Vec<OsString> },
}

/// A folder whose subfolders are to be read.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Wanted {
    pub(crate) folder: LocalPath,
    pub(crate) scope: ReadScope,
}

impl Wanted {
    fn all(folder: LocalPath) -> Self {
        Wanted { folder, scope: ReadScope::All }
    }

    /// The subfolders as they are now. Blocking: call it from a worker.
    pub(crate) fn read(&self, reader: &dyn DirReader, show_hidden: bool) -> Vec<OsString> {
        match &self.scope {
            ReadScope::All => read_subfolders(reader, &self.folder, show_hidden),
            ReadScope::Changed { changed, known } => {
                merge_subfolders(reader, &self.folder, known, changed, show_hidden)
            }
        }
    }
}

impl Tree {
    /// Bumped when the set of expanded folders changes: the window watches them.
    pub(crate) fn expanded_version(&self) -> u64 {
        self.expanded_version
    }

    /// Bumped on every change, so the pane rebuilds its rows.
    pub(crate) fn version(&self) -> u64 {
        self.version
    }

    pub(crate) fn is_expanded(&self, section: Section, folder: &LocalPath) -> bool {
        self.expanded.contains(&TreeKey { section, folder: folder.clone() })
    }

    /// Whether the folder is known to have no subfolders (no expander).
    pub(crate) fn is_leaf(&self, folder: &LocalPath) -> bool {
        matches!(self.children.get(folder), Some(Subfolders::Known(names)) if names.is_empty())
    }

    /// Expands or collapses a row; expanding reads the folder (again).
    pub(crate) fn toggle(&mut self, section: Section, folder: &LocalPath) {
        let key = TreeKey { section, folder: folder.clone() };
        if !self.expanded.remove(&key) {
            self.expanded.insert(key);
            self.children.entry(folder.clone()).or_insert(Subfolders::Reading);
            self.wanted.push(Wanted::all(folder.clone()));
        }
        self.version += 1;
        self.expanded_version += 1;
    }

    /// Expands (`true`) or collapses a row; false when it already was so.
    pub(crate) fn set_expanded(&mut self, section: Section, folder: &LocalPath, open: bool) -> bool {
        if self.is_expanded(section, folder) == open {
            return false;
        }
        self.toggle(section, folder);
        true
    }

    /// The folders waiting to be read, and this batch of reads (for [`Tree::apply_read`]); all expanded ones when
    /// hidden items were switched on or off.
    pub(crate) fn take_wanted(&mut self, show_hidden: bool) -> (Vec<Wanted>, ReadBatch) {
        if self.hidden != show_hidden {
            self.hidden = show_hidden;
            self.wanted = self.expanded.iter().map(|key| Wanted::all(key.folder.clone())).collect();
            self.wanted.sort_unstable();
            self.wanted.dedup();
        }
        let wanted = std::mem::take(&mut self.wanted);
        if !wanted.is_empty() {
            self.batch = ReadBatch(self.batch.0 + 1);
            for w in &wanted {
                self.reading.insert(w.folder.clone(), self.batch);
            }
        }
        (wanted, self.batch)
    }

    /// The subfolders of `folder` read in `batch`; ignored when a newer read of it was started since.
    pub(crate) fn apply_read(&mut self, folder: LocalPath, names: Vec<OsString>, batch: ReadBatch) {
        if self.reading.get(&folder) != Some(&batch) {
            return;
        }
        self.reading.remove(&folder);
        self.set_children(folder, names);
    }

    /// The expanded folders, each once: the ones to watch.
    pub(crate) fn watched(&self) -> Vec<PathBuf> {
        let mut folders: Vec<PathBuf> = self.expanded.iter().map(|key| key.folder.to_path_buf()).collect();
        folders.sort_unstable();
        folders.dedup();
        folders
    }

    /// The watcher reports that `folder` changed: its subfolders are read again if they are shown. Returns whether
    /// there is something to read.
    pub(crate) fn folder_changed(&mut self, folder: &LocalPath, what: &Changed) -> bool {
        if !self.expanded.iter().any(|key| key.folder == *folder) {
            // Not shown: forget what was read, so expanding it later starts from the folder itself.
            self.children.remove(folder);
            self.reading.remove(folder);
            return false;
        }
        // While a read of it runs, the subfolders known here are about to be outdated: read the whole folder.
        let known = match self.children.get(folder) {
            Some(Subfolders::Known(names)) if !self.reading.contains_key(folder) => Some(names),
            _ => None,
        };
        let scope = match (what, known) {
            (Changed::Entries(entries), Some(known)) => {
                ReadScope::Changed { changed: entries.clone(), known: known.clone() }
            }
            (Changed::Entries(_), None) | (Changed::All, _) => ReadScope::All,
        };
        // A whole read is waiting already: it covers this change.
        if !self.wanted.iter().any(|w| w.folder == *folder && w.scope == ReadScope::All) {
            self.wanted.push(Wanted { folder: folder.clone(), scope });
        }
        true
    }

    /// The subfolders of `folder` were read.
    pub(crate) fn set_children(&mut self, folder: LocalPath, names: Vec<OsString>) {
        if matches!(self.children.get(&folder), Some(Subfolders::Known(known)) if *known == names) {
            return; // a file changed, the subfolders are the same: the rows stay
        }
        self.children.insert(folder, Subfolders::Known(names));
        self.version += 1;
    }

    /// Appends `row` and, while it is expanded, its subfolder rows (recursively) to `out`.
    /// Only a folder on this computer expands.
    pub(crate) fn push_rows(&self, row: Row, out: &mut Vec<Row>) {
        let folder = row.local_folder().filter(|f| self.is_expanded(row.section, f)).cloned();
        let (section, indent) = (row.section, row.indent);
        out.push(row);
        let Some(folder) = folder.filter(|_| indent < MAX_DEPTH) else { return };
        let Some(Subfolders::Known(names)) = self.children.get(&folder) else { return };
        for name in names.iter().take(MAX_CHILDREN) {
            let title = name.to_string_lossy().into_owned().into();
            let child = Row { indent: indent + 1, ..Row::new(section, title, RowKind::Subfolder(folder.join(name))) };
            self.push_rows(child, out);
        }
        if names.len() > MAX_CHILDREN {
            let hidden = names.len() - MAX_CHILDREN;
            let more =
                Row::new(section, filemar_i18n::tf!("sidebar.more", hidden).into(), RowKind::More { folder, hidden });
            out.push(Row { indent: indent + 1, ..more.dimmed() });
        }
    }
}

/// The subfolders of `folder` (links to folders included), naturally sorted; hidden ones only with
/// `show_hidden`. Blocking: call it from a worker.
pub(super) fn read_subfolders(reader: &dyn DirReader, folder: &LocalPath, show_hidden: bool) -> Vec<OsString> {
    let mut names: Vec<(String, OsString)> = Vec::new();
    let mut links: Vec<OsString> = Vec::new();
    let keep = |name: &std::ffi::OsStr, meta: ItemMeta, names: &mut Vec<(String, OsString)>| {
        let hidden = meta.attrs.has(Attr::Hidden);
        if meta.kind.is_folder() && (show_hidden || !hidden) {
            names.push((name.to_string_lossy().to_lowercase(), name.to_owned()));
        }
    };
    let _ = reader.read_dir(folder, &mut |name, meta| {
        if meta.attrs.has(Attr::Reparse) && !meta.kind.is_folder() {
            // A link: whether it leads to a folder needs a look at its target.
            links.push(name.to_owned());
        } else {
            keep(name, meta, &mut names);
        }
    });
    if !links.is_empty() {
        reader.stat_names(folder, &links, &mut |name, meta| {
            if let Some(meta) = meta {
                keep(name, meta, &mut names);
            }
        });
    }
    names.sort_by(|a, b| filemar_fs::listing::natural_cmp(&a.0, &b.0));
    names.into_iter().map(|(_, name)| name).collect()
}

/// The subfolders of `folder` after its entries `changed` changed, from the ones `known` before: only the changed
/// entries are looked at, so a folder with many files that keeps changing is not read again and again.
fn merge_subfolders(
    reader: &dyn DirReader,
    folder: &LocalPath,
    known: &[OsString],
    changed: &[OsString],
    show_hidden: bool,
) -> Vec<OsString> {
    let mut names: Vec<OsString> = known.iter().filter(|name| !changed.contains(name)).cloned().collect();
    let before = names.len();
    reader.stat_names(folder, changed, &mut |name, meta| {
        let Some(meta) = meta else { return };
        let hidden = meta.attrs.has(Attr::Hidden);
        if meta.kind.is_folder() && (show_hidden || !hidden) {
            names.push(name.to_owned());
        }
    });
    if names.len() > before {
        let mut keyed: Vec<(String, OsString)> =
            names.into_iter().map(|name| (name.to_string_lossy().to_lowercase(), name)).collect();
        keyed.sort_by(|a, b| filemar_fs::listing::natural_cmp(&a.0, &b.0));
        names = keyed.into_iter().map(|(_, name)| name).collect();
    }
    names
}

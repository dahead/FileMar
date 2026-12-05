//! The folder tree of the navigation pane (Explorer): every folder row can be expanded to show its subfolders as
//! indented rows, which expand the same way. Subfolders are read on a worker ([`read_subfolders`]) and cached per
//! folder; expanding a folder again shows the cached ones at once and reads them anew. A row whose folder has no
//! subfolders loses its expander once that is known. The expanded folders are watched ([`Tree::watched`],
//! `crate::watch`): what changes in one is merged into its rows ([`Tree::folder_changed`]), so a created, renamed
//! or deleted subfolder shows without expanding again.

use super::row::{Row, RowState};
use filemar_core::navigation::SidebarSection as Section;
use filemar_fs::listing::{Attr, DirReader, ItemMeta};
use filemar_fs::path::LocalPath;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Subfolders shown per folder; a larger folder ends with a row that opens it in the list.
pub(super) const MAX_CHILDREN: usize = 500;

/// Deepest level a tree row can have (the indent is a `u8`, and deeper trees do not fit the pane anyway).
const MAX_DEPTH: u8 = 32;

#[derive(Default)]
pub(crate) struct Tree {
    /// Expanded rows, by section and folder (a folder can stand in several sections).
    expanded: HashSet<(Section, PathBuf)>,
    /// Subfolder names per folder, sorted; `None` while they are read for the first time.
    children: HashMap<PathBuf, Option<Vec<OsString>>>,
    /// Folders to read (taken by the window, which starts the workers).
    wanted: Vec<Wanted>,
    /// Number of the last batch of reads taken ([`Tree::take_wanted`]).
    batch: u64,
    /// Folders being read, with the batch of their newest read: only that one's result is applied, so an older
    /// read that ends last cannot bring back a deleted subfolder or drop a new one.
    reading: HashMap<PathBuf, u64>,
    /// Bumped when the set of expanded folders changes: the window watches them.
    expanded_version: u64,
    /// Bumped on every change, so the pane rebuilds its rows.
    version: u64,
    /// Whether hidden folders were included when the subfolders were read.
    hidden: bool,
}

/// A folder whose subfolders are to be read.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Wanted {
    pub(crate) folder: PathBuf,
    /// Only these entries changed, and these are the subfolders known so far (`None`: read the whole folder).
    pub(crate) changed: Option<(Vec<OsString>, Vec<OsString>)>,
}

impl Wanted {
    fn all(folder: PathBuf) -> Self {
        Wanted { folder, changed: None }
    }

    /// The subfolders as they are now (none for a folder that is not on this computer: only those expand).
    /// Blocking: call it from a worker.
    pub(crate) fn read(&self, reader: &dyn DirReader, show_hidden: bool) -> Vec<OsString> {
        let Some(folder) = crate::archive::local_path(&self.folder) else { return Vec::new() };
        match &self.changed {
            None => read_subfolders(reader, &folder, show_hidden),
            Some((changed, known)) => merge_subfolders(reader, &folder, known, changed, show_hidden),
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

    pub(crate) fn is_expanded(&self, section: Section, path: &Path) -> bool {
        self.expanded.contains(&(section, path.to_path_buf()))
    }

    /// Whether the folder is known to have no subfolders (no expander).
    pub(crate) fn is_leaf(&self, path: &Path) -> bool {
        matches!(self.children.get(path), Some(Some(c)) if c.is_empty())
    }

    /// Expands or collapses a row; expanding reads the folder (again).
    pub(crate) fn toggle(&mut self, section: Section, path: &Path) {
        let key = (section, path.to_path_buf());
        if !self.expanded.remove(&key) {
            self.expanded.insert(key);
            self.children.entry(path.to_path_buf()).or_insert(None);
            self.wanted.push(Wanted::all(path.to_path_buf()));
        }
        self.version += 1;
        self.expanded_version += 1;
    }

    /// Expands (`true`) or collapses a row; false when it already was so.
    pub(crate) fn set_expanded(&mut self, section: Section, path: &Path, open: bool) -> bool {
        if self.is_expanded(section, path) == open {
            return false;
        }
        self.toggle(section, path);
        true
    }

    /// The folders waiting to be read, and the number of this batch (for [`Tree::apply_read`]); all expanded ones
    /// when hidden items were switched on or off.
    pub(crate) fn take_wanted(&mut self, show_hidden: bool) -> (Vec<Wanted>, u64) {
        if self.hidden != show_hidden {
            self.hidden = show_hidden;
            self.wanted = self.expanded.iter().map(|(_, path)| Wanted::all(path.clone())).collect();
            self.wanted.sort_unstable();
            self.wanted.dedup();
        }
        let wanted = std::mem::take(&mut self.wanted);
        if !wanted.is_empty() {
            self.batch += 1;
            for w in &wanted {
                self.reading.insert(w.folder.clone(), self.batch);
            }
        }
        (wanted, self.batch)
    }

    /// The subfolders of `folder` read in `batch`; ignored when a newer read of it was started since.
    pub(crate) fn apply_read(&mut self, folder: PathBuf, names: Vec<OsString>, batch: u64) {
        if self.reading.get(&folder) != Some(&batch) {
            return;
        }
        self.reading.remove(&folder);
        self.set_children(folder, names);
    }

    /// The expanded folders, each once: the ones to watch.
    pub(crate) fn watched(&self) -> Vec<PathBuf> {
        let mut folders: Vec<PathBuf> = self.expanded.iter().map(|(_, path)| path.clone()).collect();
        folders.sort_unstable();
        folders.dedup();
        folders
    }

    /// The watcher reports that `folder` changed (`entries`: these of it, else anything): its subfolders are
    /// read again if they are shown. Returns whether there is something to read.
    pub(crate) fn folder_changed(&mut self, folder: &Path, entries: Option<&[OsString]>) -> bool {
        if !self.expanded.iter().any(|(_, path)| path == folder) {
            // Not shown: forget what was read, so expanding it later starts from the folder itself.
            self.children.remove(folder);
            self.reading.remove(folder);
            return false;
        }
        // While a read of it runs, the subfolders known here are about to be outdated: read the whole folder.
        let known = self.children.get(folder).and_then(|c| c.as_ref()).filter(|_| !self.reading.contains_key(folder));
        let changed = match (entries, known) {
            (Some(entries), Some(known)) => Some((entries.to_vec(), known.clone())),
            _ => None,
        };
        // A whole read is waiting already: it covers this change.
        if !self.wanted.iter().any(|w| w.folder == folder && w.changed.is_none()) {
            self.wanted.push(Wanted { folder: folder.to_path_buf(), changed });
        }
        true
    }

    /// The subfolders of `folder` were read.
    pub(crate) fn set_children(&mut self, folder: PathBuf, names: Vec<OsString>) {
        if self.children.get(&folder).is_some_and(|known| known.as_ref() == Some(&names)) {
            return; // a file changed, the subfolders are the same: the rows stay
        }
        self.children.insert(folder, Some(names));
        self.version += 1;
    }

    /// Appends `row` and, while it is expanded, its subfolder rows (recursively) to `out`.
    pub(crate) fn push_rows(&self, row: Row, out: &mut Vec<Row>) {
        let expanded = !row.file && self.is_expanded(row.section, &row.path);
        let (section, indent, path) = (row.section, row.indent, row.path.clone());
        out.push(row);
        if !expanded || indent >= MAX_DEPTH {
            return;
        }
        let Some(Some(names)) = self.children.get(&path) else { return };
        for name in names.iter().take(MAX_CHILDREN) {
            let child = Row {
                section,
                name: name.to_string_lossy().into_owned().into(),
                path: path.join(name),
                indent: indent + 1,
                state: RowState::default(),
                file: false,
                sub: true,
                tag: None,
                saved_search: false,
                place: None,
                cloud: None,
                action: None,
            };
            self.push_rows(child, out);
        }
        if names.len() > MAX_CHILDREN {
            let more = filemar_i18n::tf!("sidebar.more", names.len() - MAX_CHILDREN);
            let row = Row {
                section,
                name: more.into(),
                path,
                indent: indent + 1,
                state: RowState { dim: true, ..RowState::default() },
                file: false,
                sub: true,
                tag: None,
                saved_search: false,
                place: None,
                cloud: None,
                action: None,
            };
            out.push(row);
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

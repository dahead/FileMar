//! The folder tree of the navigation pane (Explorer): every folder row can be expanded to show its subfolders as
//! indented rows, which expand the same way. Subfolders are read on a worker ([`read_subfolders`]) and cached per
//! folder; expanding a folder again shows the cached ones at once and reads them anew. A row whose folder has no
//! subfolders loses its expander once that is known.

use super::{Row, Section, Sidebar};
use filemar_core::dir_reader::DirReader;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Subfolders shown per folder; a larger folder ends with a row that opens it in the list.
pub const MAX_CHILDREN: usize = 500;

/// Deepest level a tree row can have (the indent is a `u8`, and deeper trees do not fit the pane anyway).
const MAX_DEPTH: u8 = 32;

#[derive(Default)]
pub struct Tree {
    /// Expanded rows, by section and folder (a folder can stand in several sections).
    expanded: HashSet<(Section, PathBuf)>,
    /// Subfolder names per folder, sorted; `None` while they are read for the first time.
    children: HashMap<PathBuf, Option<Vec<OsString>>>,
    /// Folders to read (taken by the window, which starts the workers).
    wanted: Vec<PathBuf>,
    /// Bumped on every change, so the pane rebuilds its rows.
    pub version: u64,
    /// Whether hidden folders were included when the subfolders were read.
    hidden: bool,
}

impl Tree {
    pub fn is_expanded(&self, section: Section, path: &Path) -> bool {
        self.expanded.contains(&(section, path.to_path_buf()))
    }

    /// Whether the folder is known to have no subfolders (no expander).
    pub fn is_leaf(&self, path: &Path) -> bool {
        matches!(self.children.get(path), Some(Some(c)) if c.is_empty())
    }

    /// Expands or collapses a row; expanding reads the folder (again).
    pub fn toggle(&mut self, section: Section, path: &Path) {
        let key = (section, path.to_path_buf());
        if !self.expanded.remove(&key) {
            self.expanded.insert(key);
            self.children.entry(path.to_path_buf()).or_insert(None);
            self.wanted.push(path.to_path_buf());
        }
        self.version += 1;
    }

    /// Expands (`true`) or collapses a row; false when it already was so.
    pub fn set_expanded(&mut self, section: Section, path: &Path, open: bool) -> bool {
        if self.is_expanded(section, path) == open {
            return false;
        }
        self.toggle(section, path);
        true
    }

    /// The folders waiting to be read; all expanded ones when hidden items were switched on or off.
    pub fn take_wanted(&mut self, show_hidden: bool) -> Vec<PathBuf> {
        if self.hidden != show_hidden {
            self.hidden = show_hidden;
            self.wanted.extend(self.expanded.iter().map(|(_, path)| path.clone()));
            self.wanted.sort_unstable();
            self.wanted.dedup();
        }
        std::mem::take(&mut self.wanted)
    }

    /// The subfolders of `folder` were read.
    pub fn set_children(&mut self, folder: PathBuf, names: Vec<OsString>) {
        self.children.insert(folder, Some(names));
        self.version += 1;
    }
}

impl Sidebar {
    /// Appends `row` and, while it is expanded, its subfolder rows (recursively) to `out`.
    pub(super) fn push_tree(&self, row: Row, out: &mut Vec<Row>) {
        let expanded = !row.file && self.tree.is_expanded(row.section, &row.path);
        let (section, indent, path) = (row.section, row.indent, row.path.clone());
        out.push(row);
        if !expanded || indent >= MAX_DEPTH {
            return;
        }
        let Some(Some(names)) = self.tree.children.get(&path) else { return };
        for name in names.iter().take(MAX_CHILDREN) {
            let child = Row {
                section,
                name: name.to_string_lossy().into_owned().into(),
                path: path.join(name),
                indent: indent + 1,
                dim: false,
                unreachable: false,
                network: None,
                file: false,
                sub: true,
                kind: None,
                plugin: None,
            };
            self.push_tree(child, out);
        }
        if names.len() > MAX_CHILDREN {
            let more = filemar_core::tf!("… {} more", names.len() - MAX_CHILDREN);
            let row = Row {
                section,
                name: more.into(),
                path,
                indent: indent + 1,
                dim: true,
                unreachable: false,
                network: None,
                file: false,
                sub: true,
                kind: None,
                plugin: None,
            };
            out.push(row);
        }
    }
}

/// The subfolders of `folder` (links to folders included), naturally sorted; hidden ones only with
/// `show_hidden`. Blocking: call it from a worker.
pub fn read_subfolders(reader: &dyn DirReader, folder: &Path, show_hidden: bool) -> Vec<OsString> {
    let mut names: Vec<(String, OsString)> = Vec::new();
    let mut links: Vec<OsString> = Vec::new();
    let keep = |name: &std::ffi::OsStr, attrs: u32, names: &mut Vec<(String, OsString)>| {
        let hidden = attrs & filemar_core::listing::ATTR_HIDDEN != 0;
        if attrs & filemar_core::listing::ATTR_DIRECTORY != 0 && (show_hidden || !hidden) {
            names.push((name.to_string_lossy().to_lowercase(), name.to_owned()));
        }
    };
    let _ = reader.read_dir(folder, &mut |name, meta| {
        if meta.attrs & (filemar_core::listing::ATTR_REPARSE | filemar_core::listing::ATTR_DIRECTORY)
            == filemar_core::listing::ATTR_REPARSE
        {
            // A link: whether it leads to a folder needs a look at its target.
            links.push(name.to_owned());
        } else {
            keep(name, meta.attrs, &mut names);
        }
    });
    if !links.is_empty() {
        reader.stat_names(folder, &links, &mut |name, meta| {
            if let Some(meta) = meta {
                keep(name, meta.attrs, &mut names);
            }
        });
    }
    names.sort_by(|a, b| filemar_core::listing::sort::natural_cmp(&a.0, &b.0));
    names.into_iter().map(|(_, name)| name).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subfolders_are_sorted_naturally_without_files() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["b10", "b9", "a"] {
            std::fs::create_dir(dir.path().join(name)).unwrap();
        }
        std::fs::write(dir.path().join("file.txt"), "").unwrap();
        let reader = filemar_core::dir_reader::StdDirReader;
        let names = read_subfolders(&reader, dir.path(), false);
        assert_eq!(names, ["a", "b9", "b10"]);
    }

    #[test]
    fn expanding_asks_for_the_folder() {
        let mut tree = Tree::default();
        tree.toggle(Section::Favorites, Path::new("/x"));
        assert_eq!(tree.take_wanted(false), [PathBuf::from("/x")]);
    }
}

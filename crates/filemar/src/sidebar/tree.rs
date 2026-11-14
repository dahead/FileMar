//! The folder tree of the navigation pane (Explorer): every folder row can be expanded to show its subfolders as
//! indented rows, which expand the same way. Subfolders are read on a worker ([`read_subfolders`]) and cached per
//! folder; expanding a folder again shows the cached ones at once and reads them anew. A row whose folder has no
//! subfolders loses its expander once that is known. The expanded folders are watched ([`Tree::watched`],
//! `crate::watch`): what changes in one is merged into its rows ([`Tree::folder_changed`]), so a created, renamed
//! or deleted subfolder shows without expanding again.

use super::{Row, Section, Sidebar};
use filemar_core::dir_reader::DirReader;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Subfolders shown per folder; a larger folder ends with a row that opens it in the list.
pub const MAX_CHILDREN: usize = 500;

/// Deepest level a tree row can have (the indent is a `u8`, and deeper trees do not fit the pane anyway).
pub(super) const MAX_DEPTH: u8 = 32;

#[derive(Default)]
pub struct Tree {
    /// Expanded rows, by section and folder (a folder can stand in several sections).
    expanded: HashSet<(Section, PathBuf)>,
    /// Subfolder names per folder, sorted; `None` while they are read for the first time.
    children: HashMap<PathBuf, Option<Vec<OsString>>>,
    /// Folders to read (taken by the window, which starts the workers).
    wanted: Vec<Wanted>,
    /// Bumped when the set of expanded folders changes: the window watches them.
    pub expanded_version: u64,
    /// Bumped on every change, so the pane rebuilds its rows.
    pub version: u64,
    /// Whether hidden folders were included when the subfolders were read.
    hidden: bool,
    /// The plugins' nodes expanded in this pane, each held while it is (its plugin hears when no list and no pane
    /// shows its children any more). Their children are the plugins' sections' matter, the same in every window.
    nodes: HashMap<PathBuf, Option<crate::plugins::vfs::Hold>>,
}

/// A folder whose subfolders are to be read.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Wanted {
    pub folder: PathBuf,
    /// Only these entries changed, and these are the subfolders known so far (`None`: read the whole folder).
    pub changed: Option<(Vec<OsString>, Vec<OsString>)>,
}

impl Wanted {
    fn all(folder: PathBuf) -> Self {
        Wanted { folder, changed: None }
    }

    /// The subfolders as they are now. Blocking: call it from a worker.
    pub fn read(&self, reader: &dyn DirReader, show_hidden: bool) -> Vec<OsString> {
        match &self.changed {
            None => read_subfolders(reader, &self.folder, show_hidden),
            Some((changed, known)) => merge_subfolders(reader, &self.folder, known, changed, show_hidden),
        }
    }
}

impl Tree {
    pub fn is_expanded(&self, section: Section, path: &Path) -> bool {
        self.expanded.contains(&(section, path.to_path_buf()))
    }

    /// Whether the plugin's node `path` is expanded.
    pub fn is_node_expanded(&self, path: &Path) -> bool {
        self.nodes.contains_key(path)
    }

    /// Expands (`true`) or collapses a plugin's node; false when it already was so.
    pub fn set_node_expanded(&mut self, path: &Path, open: bool) -> bool {
        if self.is_node_expanded(path) == open {
            return false;
        }
        if open {
            self.nodes.insert(path.to_path_buf(), crate::plugins::vfs::Hold::new(path));
        } else {
            self.nodes.remove(path);
        }
        self.version += 1;
        true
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
            self.wanted.push(Wanted::all(path.to_path_buf()));
        }
        self.version += 1;
        self.expanded_version += 1;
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
    pub fn take_wanted(&mut self, show_hidden: bool) -> Vec<Wanted> {
        if self.hidden != show_hidden {
            self.hidden = show_hidden;
            self.wanted = self.expanded.iter().map(|(_, path)| Wanted::all(path.clone())).collect();
            self.wanted.sort_unstable();
            self.wanted.dedup();
        }
        std::mem::take(&mut self.wanted)
    }

    /// The expanded folders, each once: the ones to watch.
    pub fn watched(&self) -> Vec<PathBuf> {
        let mut folders: Vec<PathBuf> = self.expanded.iter().map(|(_, path)| path.clone()).collect();
        folders.sort_unstable();
        folders.dedup();
        folders
    }

    /// The watcher reports that `folder` changed (`entries`: these of it, else anything): its subfolders are
    /// read again if they are shown. Returns whether there is something to read.
    pub fn folder_changed(&mut self, folder: &Path, entries: Option<&[OsString]>) -> bool {
        if !self.expanded.iter().any(|(_, path)| path == folder) {
            // Not shown: forget what was read, so expanding it later starts from the folder itself.
            self.children.remove(folder);
            return false;
        }
        let known = self.children.get(folder).and_then(|c| c.as_ref());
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
    pub fn set_children(&mut self, folder: PathBuf, names: Vec<OsString>) {
        if self.children.get(&folder).is_some_and(|known| known.as_ref() == Some(&names)) {
            return; // a file changed, the subfolders are the same: the rows stay
        }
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

/// The subfolders of `folder` after its entries `changed` changed, from the ones `known` before: only the changed
/// entries are looked at, so a folder with many files that keeps changing is not read again and again.
fn merge_subfolders(
    reader: &dyn DirReader,
    folder: &Path,
    known: &[OsString],
    changed: &[OsString],
    show_hidden: bool,
) -> Vec<OsString> {
    let mut names: Vec<OsString> = known.iter().filter(|name| !changed.contains(name)).cloned().collect();
    let before = names.len();
    reader.stat_names(folder, changed, &mut |name, meta| {
        let Some(meta) = meta else { return };
        let hidden = meta.attrs & filemar_core::listing::ATTR_HIDDEN != 0;
        if meta.attrs & filemar_core::listing::ATTR_DIRECTORY != 0 && (show_hidden || !hidden) {
            names.push(name.to_owned());
        }
    });
    if names.len() > before {
        let mut keyed: Vec<(String, OsString)> =
            names.into_iter().map(|name| (name.to_string_lossy().to_lowercase(), name)).collect();
        keyed.sort_by(|a, b| filemar_core::listing::sort::natural_cmp(&a.0, &b.0));
        names = keyed.into_iter().map(|(_, name)| name).collect();
    }
    names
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
        assert_eq!(tree.take_wanted(false), [Wanted::all(PathBuf::from("/x"))]);
        assert_eq!(tree.watched(), [PathBuf::from("/x")]);
    }

    #[test]
    fn an_expanded_node_of_a_plugin_shows_its_children_below_it() {
        use crate::plugins::places::Places;
        use filemar_plugin_host::client::SidebarEntry;
        let node = |id: &str, has_children| SidebarEntry {
            label: id.to_owned(),
            path: filemar_core::chain::path("tree-test", "db", &[id]),
            node_type: "table".into(),
            container: true,
            has_children,
            ..SidebarEntry::default()
        };
        let (view, mut places) = (Default::default(), Places::default());
        places.add_section("tree-test", "tables".into(), "Tables".into(), None);
        places.set_entries("tree-test", "tables", vec![node("users", true), node("log", false)], &view);
        let mut settings = filemar_core::settings::Settings::default();
        settings.pinned_folders.clear();
        let (net, pins) = (Default::default(), Default::default());
        let case = filemar_core::paths::PathCase::Sensitive;
        let rows = |side: &mut Sidebar, places: &Places| {
            let sources =
                super::super::Sources { locations: None, net: &net, pins: &pins, bookmarks: None, places, case };
            side.sync(&settings, 0, &sources);
            let plugin = side.visible_rows().filter(|r| r.plugin.is_some());
            plugin.map(|r| (r.name.to_string(), r.indent)).collect::<Vec<_>>()
        };
        let mut side = Sidebar::default();
        assert_eq!(rows(&mut side, &places), [("users".to_owned(), 0), ("log".to_owned(), 0)]);
        let users = PathBuf::from(filemar_core::chain::path("tree-test", "db", &["users"]));
        assert!(side.tree.set_node_expanded(&users, true) && !side.tree.set_node_expanded(&users, true));
        // Nobody asked for the children yet: the window does, and the rows follow when they are read.
        assert_eq!(rows(&mut side, &places).len(), 2);
        assert_eq!(std::mem::take(&mut side.unread_nodes), std::slice::from_ref(&users));
        places.want_children(&users);
        places.set_children("tree-test", users.to_str().unwrap(), vec![node("users|r1", false)], &view);
        let shown = rows(&mut side, &places);
        assert_eq!(shown, [("users".to_owned(), 0), ("users|r1".to_owned(), 1), ("log".to_owned(), 0)]);
        assert!(side.unread_nodes.is_empty());
        // A node found to have no children loses its expander.
        places.set_children("tree-test", users.to_str().unwrap(), Vec::new(), &view);
        rows(&mut side, &places);
        let expands = |side: &Sidebar| side.visible_rows().find_map(|r| r.plugin.as_ref().map(|p| p.has_children));
        assert_eq!(expands(&side), Some(false));
        side.tree.set_node_expanded(&users, false);
        assert_eq!(rows(&mut side, &places).len(), 2);
    }

    /// The tree showed the subfolders as they were when the folder was expanded, for good.
    #[test]
    fn a_changed_folder_is_read_again_while_it_is_expanded() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        for name in ["old", "stays", "file"] {
            std::fs::create_dir(folder.join(name)).unwrap();
        }
        let reader = filemar_core::dir_reader::StdDirReader;
        let mut tree = Tree::default();
        tree.toggle(Section::Favorites, folder);
        for wanted in tree.take_wanted(false) {
            tree.set_children(wanted.folder.clone(), wanted.read(&reader, false));
        }
        let version = tree.version;

        // Renamed, created, a folder replaced by a file, and a file that only changed.
        std::fs::rename(folder.join("old"), folder.join("renamed")).unwrap();
        std::fs::create_dir(folder.join("a10")).unwrap();
        std::fs::create_dir(folder.join("a9")).unwrap();
        std::fs::remove_dir(folder.join("file")).unwrap();
        std::fs::write(folder.join("file"), "").unwrap();
        let changed: Vec<OsString> = ["old", "renamed", "a10", "a9", "file"].map(OsString::from).to_vec();
        assert!(tree.folder_changed(folder, Some(&changed)));
        let wanted = tree.take_wanted(false);
        assert_eq!(wanted.len(), 1);
        assert!(wanted[0].changed.is_some(), "only the changed entries are looked at");
        tree.set_children(folder.to_path_buf(), wanted[0].read(&reader, false));
        assert_eq!(tree.children[folder].as_ref().unwrap(), &["a9", "a10", "renamed", "stays"].map(OsString::from));
        assert_ne!(tree.version, version);

        // A file changed: the same subfolders, the rows are not built again.
        let version = tree.version;
        std::fs::write(folder.join("notes.txt"), "").unwrap();
        assert!(tree.folder_changed(folder, Some(&[OsString::from("notes.txt")])));
        let wanted = tree.take_wanted(false);
        tree.set_children(folder.to_path_buf(), wanted[0].read(&reader, false));
        assert_eq!(tree.version, version);

        // Anything may have changed: the whole folder. A folder that is not expanded is only forgotten.
        assert!(tree.folder_changed(folder, None));
        assert_eq!(tree.take_wanted(false), [Wanted::all(folder.to_path_buf())]);
        tree.toggle(Section::Favorites, folder);
        assert!(!tree.folder_changed(folder, None));
        assert!(!tree.children.contains_key(folder));
    }
}

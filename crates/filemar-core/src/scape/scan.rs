//! The subfolder scan of the landscape view: the shown folder's subfolders read a few levels deep on a worker,
//! breadth first (near levels fill first), limited per folder and in total, links and other file systems not
//! entered. The result is one flat tree with all names in one string: a folder's children are consecutive
//! nodes, its files (largest first) before its folders (by name).

use super::class::FileClass;
use crate::control::{Cancelled, Control};
use crate::dir_reader::DirReader;
use crate::listing::sort::natural_cmp;
use crate::listing::{ATTR_DIRECTORY, ATTR_HIDDEN, ATTR_REPARSE};
use std::collections::VecDeque;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// No node (the parent of a top folder).
pub const NONE: u32 = u32::MAX;

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Folder levels read below the shown folder (its subfolders are level 1).
    pub levels: u8,
    pub files_per_dir: u32,
    pub dirs_per_dir: u32,
    /// Nodes in the whole tree.
    pub max_nodes: u32,
    pub show_hidden: bool,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { levels: 2, files_per_dir: 100, dirs_per_dir: 24, max_nodes: 5000, show_hidden: false }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    File(FileClass),
    /// `read`: its entries are in the tree (false: below the levels read, or not entered).
    Folder {
        read: bool,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct Node {
    name_start: u32,
    name_len: u32,
    pub parent: u32,
    pub kind: NodeKind,
    /// Bytes of a file.
    pub size: u64,
    /// First child; then `files` files and `dirs` folders.
    pub first: u32,
    pub files: u32,
    pub dirs: u32,
    /// Entries of a folder that was read (the shown ones and those left out).
    pub entries: u32,
}

impl Node {
    pub fn is_folder(&self) -> bool {
        matches!(self.kind, NodeKind::Folder { .. })
    }
}

/// The scanned subfolders: node `i < tops` is the shown folder's `i`-th subfolder as passed to [`scan`].
#[derive(Clone, Debug, Default)]
pub struct Tree {
    pub nodes: Vec<Node>,
    pub tops: u32,
    names: String,
    /// Original names that are not valid Unicode (rare), by node. `names` holds a lossy copy.
    raw_names: Vec<(u32, OsString)>,
}

impl Tree {
    pub fn name(&self, node: u32) -> &str {
        let n = &self.nodes[node as usize];
        &self.names[n.name_start as usize..(n.name_start + n.name_len) as usize]
    }

    /// The name of `node` on disk (differs from [`Tree::name`] only for names that are not valid Unicode).
    pub fn os_name(&self, node: u32) -> &OsStr {
        match self.raw_names.binary_search_by_key(&node, |(n, _)| *n) {
            Ok(pos) => &self.raw_names[pos].1,
            Err(_) => OsStr::new(self.name(node)),
        }
    }

    /// The children of `node`: files, then folders.
    pub fn children(&self, node: u32) -> std::ops::Range<u32> {
        let n = &self.nodes[node as usize];
        n.first..n.first + n.files + n.dirs
    }

    /// The path of `node` below `root` (the shown folder).
    pub fn path(&self, root: &Path, node: u32) -> PathBuf {
        let mut chain = Vec::new();
        let mut n = node;
        while n != NONE {
            chain.push(n);
            n = self.nodes[n as usize].parent;
        }
        let mut path = root.to_path_buf();
        for &n in chain.iter().rev() {
            path.push(self.os_name(n));
        }
        path
    }

    /// Adds a node; `raw` is the name on disk when `name` is a lossy copy of it.
    fn push(&mut self, name: &str, raw: Option<&OsStr>, parent: u32, kind: NodeKind, size: u64) -> u32 {
        let name_start = self.names.len() as u32;
        self.names.push_str(name);
        if let Some(raw) = raw {
            self.raw_names.push((self.nodes.len() as u32, raw.to_owned()));
        }
        self.nodes.push(Node {
            name_start,
            name_len: name.len() as u32,
            parent,
            kind,
            size,
            first: 0,
            files: 0,
            dirs: 0,
            entries: 0,
        });
        (self.nodes.len() - 1) as u32
    }
}

/// An entry of the folder being read: its name in the scratch text, size or attributes.
struct Entry {
    name: (u32, u32),
    /// The name on disk when it is not valid Unicode (the scratch text holds a lossy copy).
    raw: Option<OsString>,
    size: u64,
    attrs: u32,
}

/// Reads the subfolders `tops` of `root` (names of folders in `root`, as on disk) up to `limits`.
pub fn scan(
    root: &Path,
    tops: &[impl AsRef<OsStr>],
    reader: &dyn DirReader,
    limits: Limits,
    control: &Control,
) -> Result<Tree, Cancelled> {
    let volumes = reader.volumes(root);
    let mut tree = Tree::default();
    for name in tops {
        let name = name.as_ref();
        let raw = name.to_str().is_none().then_some(name);
        tree.push(&name.to_string_lossy(), raw, NONE, NodeKind::Folder { read: false }, 0);
    }
    tree.tops = tops.len() as u32;
    let mut queue: VecDeque<(u32, PathBuf, u8)> =
        tops.iter().enumerate().map(|(i, name)| (i as u32, root.join(name.as_ref()), 1)).collect();
    let (mut text, mut files, mut dirs) = (String::new(), Vec::<Entry>::new(), Vec::<Entry>::new());
    while let Some((node, path, level)) = queue.pop_front() {
        control.checkpoint()?;
        if tree.nodes.len() as u32 >= limits.max_nodes {
            break;
        }
        text.clear();
        files.clear();
        dirs.clear();
        let mut entries = 0u32;
        let read = reader.read_dir(&path, &mut |name, meta| {
            entries += 1;
            if !limits.show_hidden && meta.attrs & ATTR_HIDDEN != 0 {
                return;
            }
            let raw = name.to_str().is_none().then(|| name.to_owned());
            let name = name.to_string_lossy();
            let e = Entry { name: (text.len() as u32, name.len() as u32), raw, size: meta.size, attrs: meta.attrs };
            text.push_str(&name);
            if meta.attrs & ATTR_DIRECTORY != 0 { dirs.push(e) } else { files.push(e) }
        });
        if read.is_err() {
            continue;
        }
        let name_of = |e: &Entry| &text[e.name.0 as usize..(e.name.0 + e.name.1) as usize];
        files.sort_unstable_by(|a, b| b.size.cmp(&a.size).then_with(|| natural_cmp(name_of(a), name_of(b))));
        dirs.sort_unstable_by(|a, b| natural_cmp(name_of(a), name_of(b)));
        let room = limits.max_nodes.saturating_sub(tree.nodes.len() as u32);
        let file_take = (files.len() as u32).min(limits.files_per_dir).min(room);
        let dir_take = (dirs.len() as u32).min(limits.dirs_per_dir).min(room - file_take);
        let first = tree.nodes.len() as u32;
        for e in &files[..file_take as usize] {
            let name = name_of(e);
            tree.push(name, e.raw.as_deref(), node, NodeKind::File(FileClass::of_name(name)), e.size);
        }
        for e in &dirs[..dir_take as usize] {
            let name = name_of(e);
            let child = tree.push(name, e.raw.as_deref(), node, NodeKind::Folder { read: false }, 0);
            if level < limits.levels {
                let child_path = path.join(e.raw.as_deref().unwrap_or(OsStr::new(name)));
                if e.attrs & ATTR_REPARSE == 0 && volumes.enters(reader, &child_path, e.attrs) {
                    queue.push_back((child, child_path, level + 1));
                }
            }
        }
        let n = &mut tree.nodes[node as usize];
        n.kind = NodeKind::Folder { read: true };
        (n.first, n.files, n.dirs, n.entries) = (first, file_take, dir_take, entries);
    }
    Ok(tree)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dir_reader::StdDirReader;
    use std::fs;

    fn sample() -> (tempfile::TempDir, Tree) {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        fs::create_dir_all(d.join("a/b/c/d")).unwrap();
        fs::write(d.join("a/small.txt"), [0u8; 1]).unwrap();
        fs::write(d.join("a/big.rs"), [0u8; 100]).unwrap();
        fs::write(d.join("a/.hidden"), [0u8; 5]).unwrap();
        fs::write(d.join("a/b/x.png"), [0u8; 3]).unwrap();
        let tree = scan(d, &["a"], &StdDirReader, Limits::default(), &Control::new()).unwrap();
        (dir, tree)
    }

    #[test]
    fn files_come_largest_first() {
        let (_d, t) = sample();
        let names: Vec<&str> = t.children(0).map(|n| t.name(n)).collect();
        assert_eq!(names, ["big.rs", "small.txt", "b"]);
    }

    #[test]
    fn second_level_is_read() {
        let (_d, t) = sample();
        let b = t.children(0).find(|&n| t.name(n) == "b").unwrap();
        assert_eq!(t.nodes[b as usize].kind, NodeKind::Folder { read: true });
    }

    #[test]
    fn third_level_is_not_read() {
        let (_d, t) = sample();
        let b = t.children(0).find(|&n| t.name(n) == "b").unwrap();
        let c = t.children(b).find(|&n| t.name(n) == "c").unwrap();
        assert_eq!(t.nodes[c as usize].kind, NodeKind::Folder { read: false });
    }

    #[test]
    fn hidden_entries_are_left_out_but_counted() {
        let (_d, t) = sample();
        assert_eq!((t.nodes[0].files, t.nodes[0].entries), (2, 4));
    }

    #[test]
    fn path_joins_the_chain_of_names() {
        let (d, t) = sample();
        let b = t.children(0).find(|&n| t.name(n) == "b").unwrap();
        let x = t.children(b).next().unwrap();
        assert_eq!(t.path(d.path(), x), d.path().join("a/b/x.png"));
    }

    #[cfg(unix)]
    #[test]
    fn names_that_are_not_unicode_keep_their_path() {
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::tempdir().unwrap();
        let top = OsStr::from_bytes(b"t\xff");
        fs::create_dir_all(dir.path().join(top).join(OsStr::from_bytes(b"s\xfe"))).unwrap();
        let t = scan(dir.path(), &[top], &StdDirReader, Limits::default(), &Control::new()).unwrap();
        assert_eq!(t.nodes[0].kind, NodeKind::Folder { read: true });
        let s = t.children(0).next().unwrap();
        assert_eq!(t.nodes[s as usize].kind, NodeKind::Folder { read: true });
        assert!(t.path(dir.path(), s).is_dir());
    }

    #[test]
    fn node_limit_stops_the_scan() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..10 {
            fs::create_dir_all(dir.path().join(format!("t/{i}"))).unwrap();
        }
        let limits = Limits { max_nodes: 5, ..Limits::default() };
        let t = scan(dir.path(), &["t"], &StdDirReader, limits, &Control::new()).unwrap();
        assert_eq!(t.nodes.len(), 5);
    }
}

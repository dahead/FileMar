//! The subfolder scan of the landscape view: the shown folder's subfolders read a few levels deep on a worker,
//! breadth first (near levels fill first), limited per folder and in total, links and other file systems not
//! entered. The result is one flat tree with all names in one string: a folder's children are consecutive
//! nodes, its files (largest first) before its folders (by name). Every folder also sums the sizes and the newest
//! change of everything read below it, so its platform can show how big and how fresh it is. Each name is stored a
//! second time in lowercase, so searching the tree converts nothing per keystroke. Every node keeps [`flags`] for
//! what the FSN view shows beyond size and age: hidden, a link, a folder without access, another file system.

use super::class::FileClass;
use crate::control::{Cancelled, Control};
use crate::dir_reader::DirReader;
use crate::listing::sort::natural_cmp;
use crate::listing::{ATTR_DIRECTORY, ATTR_HIDDEN, ATTR_LINK, ATTR_REPARSE};
use std::collections::VecDeque;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// No node (the parent of a top folder).
pub const NONE: u32 = u32::MAX;

/// Bits of [`Node::flags`] (and of a scene block's flags, which add those of the shown items).
pub mod flags {
    /// A hidden item (only in the tree when hidden items are shown).
    pub const HIDDEN: u8 = 1;
    /// A symbolic link or junction (a folder one is not entered).
    pub const LINK: u8 = 2;
    /// A folder that could not be read for lack of permission.
    pub const DENIED: u8 = 4;
    /// A folder where another file system is mounted (another disk, a network share): not entered.
    pub const FOREIGN: u8 = 8;
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Folder levels read below the shown folder (its subfolders are level 1).
    pub levels: u8,
    pub files_per_dir: u32,
    pub dirs_per_dir: u32,
    /// Nodes in the whole tree.
    pub max_nodes: u32,
    pub show_hidden: bool,
    /// The shown folder's subfolders are entered also where another file system is mounted (deeper folders never
    /// are): the landscape shows them, the timeline counts their entries.
    pub mounted_tops: bool,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            levels: 2,
            files_per_dir: 100,
            dirs_per_dir: 24,
            max_nodes: 5000,
            show_hidden: false,
            mounted_tops: true,
        }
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
    pub(super) name_start: u32,
    pub(super) name_len: u32,
    /// Length of the lowercase name, which follows the name in [`Tree::names`].
    pub(super) lower_len: u32,
    pub parent: u32,
    pub kind: NodeKind,
    /// Bytes of a file; of a folder, the sum of all files read in it and below (also those not placed).
    pub size: u64,
    /// Bytes of all of a read folder's own files (also those not placed); 0 for a file.
    pub own: u64,
    /// Last write time of a file (seconds since the Unix epoch, 0 = unknown); of a folder, the newest of its own
    /// and of everything read below it.
    pub modified: i64,
    /// A folder's `size` is exact: it and every folder below were read whole, nothing hidden left out. Otherwise
    /// the size is a lower bound.
    pub complete: bool,
    /// First child; then `files` files and `dirs` folders.
    pub first: u32,
    pub files: u32,
    pub dirs: u32,
    /// Entries of a folder that was read (the shown ones and those left out).
    pub entries: u32,
    /// What it is beyond its kind ([`flags`]).
    pub flags: u8,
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
    /// Every name followed by its lowercase form.
    pub(super) names: String,
    /// Original names that are not valid Unicode (rare), by node. `names` holds a lossy copy.
    pub(super) raw_names: Vec<(u32, OsString)>,
}

impl Tree {
    pub fn name(&self, node: u32) -> &str {
        let n = &self.nodes[node as usize];
        &self.names[n.name_start as usize..(n.name_start + n.name_len) as usize]
    }

    /// The name of `node` in lowercase (per character, as the listing lowercases names, so the filter's text
    /// matches it alike).
    pub fn lower(&self, node: u32) -> &str {
        let n = &self.nodes[node as usize];
        let start = (n.name_start + n.name_len) as usize;
        &self.names[start..start + n.lower_len as usize]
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

    /// The node at `path` (below `root`, the shown folder), found by its names.
    pub fn find(&self, root: &Path, path: &Path) -> Option<u32> {
        let mut found = None;
        for part in path.strip_prefix(root).ok()?.iter() {
            let mut among = match found {
                None => 0..self.tops,
                Some(n) => self.children(n),
            };
            found = Some(among.find(|&c| self.os_name(c) == part)?);
        }
        found
    }

    /// Adds a node; `raw` is the name on disk when `name` is a lossy copy of it.
    fn push(&mut self, name: &str, raw: Option<&OsStr>, parent: u32, kind: NodeKind, size: u64, modified: i64) -> u32 {
        let name_start = self.names.len() as u32;
        self.names.push_str(name);
        if name.is_ascii() {
            self.names.extend(name.bytes().map(|b| b.to_ascii_lowercase() as char));
        } else {
            self.names.extend(name.chars().flat_map(char::to_lowercase));
        }
        let lower_len = self.names.len() as u32 - name_start - name.len() as u32;
        if let Some(raw) = raw {
            self.raw_names.push((self.nodes.len() as u32, raw.to_owned()));
        }
        self.nodes.push(Node {
            name_start,
            name_len: name.len() as u32,
            lower_len,
            parent,
            kind,
            size,
            own: 0,
            modified,
            complete: false,
            first: 0,
            files: 0,
            dirs: 0,
            entries: 0,
            flags: 0,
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
    modified: i64,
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
        tree.push(&name.to_string_lossy(), raw, NONE, NodeKind::Folder { read: false }, 0, 0);
    }
    tree.tops = tops.len() as u32;
    let mut queue = VecDeque::<(u32, PathBuf, u8)>::new();
    for (i, name) in tops.iter().enumerate() {
        let path = root.join(name.as_ref());
        if !limits.mounted_tops && volumes.mount_points.contains(&path) {
            tree.nodes[i].flags = flags::FOREIGN;
        } else {
            queue.push_back((i as u32, path, 1));
        }
    }
    let (mut text, mut files, mut dirs) = (String::new(), Vec::<Entry>::new(), Vec::<Entry>::new());
    while let Some((node, path, level)) = queue.pop_front() {
        control.checkpoint()?;
        if tree.nodes.len() as u32 >= limits.max_nodes {
            break;
        }
        text.clear();
        files.clear();
        dirs.clear();
        let (mut entries, mut hidden) = (0u32, false);
        let read = reader.read_dir(&path, &mut |name, meta| {
            entries += 1;
            if !limits.show_hidden && meta.attrs & ATTR_HIDDEN != 0 {
                hidden = true;
                return;
            }
            let raw = name.to_str().is_none().then(|| name.to_owned());
            let name = name.to_string_lossy();
            let (size, modified, attrs) = (meta.size, meta.modified, meta.attrs);
            let e = Entry { name: (text.len() as u32, name.len() as u32), raw, size, modified, attrs };
            text.push_str(&name);
            if meta.attrs & ATTR_DIRECTORY != 0 { dirs.push(e) } else { files.push(e) }
        });
        if let Err(e) = read {
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                tree.nodes[node as usize].flags |= flags::DENIED;
            }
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
            let kind = NodeKind::File(FileClass::of_name(name));
            let child = tree.push(name, e.raw.as_deref(), node, kind, e.size, e.modified);
            tree.nodes[child as usize].flags = entry_flags(e.attrs);
        }
        for e in &dirs[..dir_take as usize] {
            let name = name_of(e);
            let child = tree.push(name, e.raw.as_deref(), node, NodeKind::Folder { read: false }, 0, e.modified);
            let mut bits = entry_flags(e.attrs);
            if level < limits.levels {
                let child_path = path.join(e.raw.as_deref().unwrap_or(OsStr::new(name)));
                if e.attrs & ATTR_REPARSE == 0 && volumes.enters(reader, &child_path, e.attrs) {
                    queue.push_back((child, child_path, level + 1));
                } else if bits & flags::LINK == 0 {
                    // Not a link, yet not entered: a mount point (or a volume mounted in a folder on Windows).
                    bits |= flags::FOREIGN;
                }
            }
            tree.nodes[child as usize].flags = bits;
        }
        // Every file counts towards the folder's size, also those not placed.
        let bytes = files.iter().map(|e| e.size).sum::<u64>();
        let newest = files.iter().chain(&dirs).map(|e| e.modified).max().unwrap_or(0);
        let n = &mut tree.nodes[node as usize];
        n.kind = NodeKind::Folder { read: true };
        (n.first, n.files, n.dirs, n.entries) = (first, file_take, dir_take, entries);
        (n.size, n.own, n.modified) = (bytes, bytes, n.modified.max(newest));
        n.complete = !hidden && dir_take as usize == dirs.len();
    }
    tree.sum_up();
    Ok(tree)
}

/// The [`flags`] an entry's attributes give.
fn entry_flags(attrs: u32) -> u8 {
    let hidden = if attrs & ATTR_HIDDEN != 0 { flags::HIDDEN } else { 0 };
    hidden | if attrs & ATTR_LINK != 0 { flags::LINK } else { 0 }
}

impl Tree {
    /// Adds each folder's size and newest change to its parent's, deepest first (a child always comes after its
    /// parent), so a folder holds the totals of everything read below it.
    fn sum_up(&mut self) {
        for i in (0..self.nodes.len()).rev() {
            let n = self.nodes[i];
            if !n.is_folder() || n.parent == NONE {
                continue;
            }
            let p = &mut self.nodes[n.parent as usize];
            p.size += n.size;
            p.modified = p.modified.max(n.modified);
            p.complete &= n.complete;
        }
    }
}

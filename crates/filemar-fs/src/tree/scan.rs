//! The subfolder scan: the shown folder's subfolders read a few levels deep on a worker, breadth
//! first (near levels fill first; a batch of folders read in parallel, taken in in order), limited per folder and in
//! total, links and other file systems not entered. The result is one flat tree with all names in one string: a
//! folder's children are consecutive nodes, its files (largest first) before its folders (by name). Every folder also
//! sums the sizes and the newest change of everything read below it, so a view can show how big and how fresh it
//! is. Each name is stored a second time in lowercase, so searching the tree converts nothing per keystroke. Every node
//! keeps [`flags`] for what the FSN view shows beyond size and age: hidden, a link, a folder without access, another
//! file system.

use super::class::FileClass;
use crate::control::{Cancelled, Control};
use crate::listing::DirReader;
use crate::listing::Ext;
use crate::listing::natural_cmp;
use crate::listing::{Attr, Attrs, ItemKind};
use crate::path::LocalPath;
use crate::time::Timestamp;
use rayon::prelude::*;
use rayon::{ThreadPool, ThreadPoolBuilder};
use std::collections::VecDeque;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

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
    /// Where its names are in [`Tree::names`].
    pub name: NameSpan,
    pub parent: u32,
    pub kind: NodeKind,
    /// Bytes of a file; of a folder, the sum of all files read in it and below (also those not placed).
    pub size: u64,
    /// Bytes of all of a read folder's own files (also those not placed); 0 for a file.
    pub own: u64,
    /// Last write time of a file; of a folder, the newest of its own and of everything read below it (an unknown
    /// time is older than every known one).
    pub modified: Option<Timestamp>,
    /// A folder's `size` is exact: it and every folder below were read whole, nothing hidden left out. Otherwise
    /// the size is a lower bound.
    pub complete: bool,
    /// First child; then `files` files and `dirs` folders.
    pub first: u32,
    pub files: u32,
    pub dirs: u32,
    /// Entries of a folder that was read (the shown ones and those left out).
    pub entries: u32,
    /// What it is beyond its kind ([`Node::HIDDEN`] …).
    pub flags: u8,
}

/// A node's name in the tree's name arena: the name, then its lowercase form.
#[derive(Clone, Copy, Debug)]
pub struct NameSpan {
    start: u32,
    len: u32,
    /// Length of the lowercase name, which follows the name.
    lower: u32,
}

impl Node {
    // Bits of `flags` (and of a scene block's flags, which add those of the shown items).
    /// A hidden item (only in the tree when hidden items are shown).
    pub const HIDDEN: u8 = 1;
    /// A symbolic link or junction (a folder one is not entered).
    pub const LINK: u8 = 2;
    /// A folder that could not be read for lack of permission.
    pub const DENIED: u8 = 4;
    /// A folder where another file system is mounted (another disk, a network share): not entered.
    pub const FOREIGN: u8 = 8;

    pub fn is_folder(&self) -> bool {
        matches!(self.kind, NodeKind::Folder { .. })
    }
}

/// The scanned subfolders: node `i < tops` is the shown folder's `i`-th subfolder as passed to [`scan`].
#[derive(Clone, Debug, Default)]
pub struct Tree {
    nodes: Vec<Node>,
    /// Node `i < tops` is the shown folder's `i`-th subfolder.
    tops: u32,
    /// Every name followed by its lowercase form.
    names: String,
    /// Original names that are not valid Unicode (rare), by node. `names` holds a lossy copy.
    raw_names: Vec<(u32, OsString)>,
}

impl Tree {
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    /// The shown folder's subfolders: nodes `0..tops`.
    pub fn tops(&self) -> u32 {
        self.tops
    }

    /// Node `i`, to change its values (a tree built from another one).
    pub(crate) fn node_mut(&mut self, i: u32) -> &mut Node {
        &mut self.nodes[i as usize]
    }

    pub(crate) fn set_tops(&mut self, tops: u32) {
        self.tops = tops;
    }

    pub fn name(&self, node: u32) -> &str {
        let n = &self.nodes[node as usize].name;
        &self.names[n.start as usize..(n.start + n.len) as usize]
    }

    /// The name of `node` in lowercase (per character, as the listing lowercases names, so the filter's text
    /// matches it alike).
    pub fn lower(&self, node: u32) -> &str {
        let n = &self.nodes[node as usize].name;
        let start = (n.start + n.len) as usize;
        &self.names[start..start + n.lower as usize]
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

    /// A tree without reading anything: folder `top` (node 0) and its subfolders `children` (none of them read), for
    /// folders that are not scanned (server folders, search results, virtual folders).
    pub fn flat<'a>(top: &OsStr, children: impl IntoIterator<Item = &'a OsStr>) -> Tree {
        let mut tree = Tree::default();
        let lossy = |name: &OsStr| (name.to_string_lossy().into_owned(), name.to_str().is_none());
        let (name, raw) = lossy(top);
        tree.push(&name, raw.then_some(top), NONE, NodeKind::Folder { read: true }, 0, None);
        tree.tops = 1;
        for child in children {
            let (name, raw) = lossy(child);
            tree.push(&name, raw.then_some(child), 0, NodeKind::Folder { read: false }, 0, None);
        }
        let dirs = tree.nodes.len() as u32 - 1;
        let n = &mut tree.nodes[0];
        (n.first, n.dirs) = (1, dirs);
        n.entries = n.dirs;
        tree
    }

    /// Adds a node; `raw` is the name on disk when `name` is a lossy copy of it.
    pub(crate) fn push(
        &mut self,
        name: &str,
        raw: Option<&OsStr>,
        parent: u32,
        kind: NodeKind,
        size: u64,
        modified: Option<Timestamp>,
    ) -> u32 {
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
            name: NameSpan { start: name_start, len: name.len() as u32, lower: lower_len },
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

/// Folders of the queue read at once.
const BATCH: usize = 64;
/// Most threads reading folders.
const MAX_READ_THREADS: usize = 8;

/// An entry of a folder read: its name in the folder's text, size, kind and attributes.
struct Entry {
    name: (u32, u32),
    /// The name on disk when it is not valid Unicode (the text holds a lossy copy).
    raw: Option<OsString>,
    size: u64,
    modified: Option<Timestamp>,
    kind: ItemKind,
    attrs: Attrs,
}

/// A folder read: its files (largest first) and folders (by name) with their names in one text, how many entries
/// it has and whether hidden ones were left out.
#[derive(Default)]
struct Folder {
    text: String,
    files: Vec<Entry>,
    dirs: Vec<Entry>,
    entries: u32,
    hidden: bool,
}

impl Folder {
    fn name(&self, e: &Entry) -> &str {
        &self.text[e.name.0 as usize..(e.name.0 + e.name.1) as usize]
    }

    fn read(reader: &dyn DirReader, path: &LocalPath, show_hidden: bool) -> std::io::Result<Folder> {
        let mut f = Folder::default();
        let Folder { text, files, dirs, entries, hidden } = &mut f;
        reader.read_dir(path, &mut |name, meta| {
            *entries += 1;
            if !show_hidden && meta.attrs.has(Attr::Hidden) {
                *hidden = true;
                return;
            }
            let raw = name.to_str().is_none().then(|| name.to_owned());
            let name = name.to_string_lossy();
            let (size, modified, kind, attrs) = (meta.size, meta.modified, meta.kind, meta.attrs);
            let e = Entry { name: (text.len() as u32, name.len() as u32), raw, size, modified, kind, attrs };
            text.push_str(&name);
            if kind.is_folder() { dirs.push(e) } else { files.push(e) }
        })?;
        let (mut files, mut dirs) = (std::mem::take(&mut f.files), std::mem::take(&mut f.dirs));
        files.sort_unstable_by(|a, b| b.size.cmp(&a.size).then_with(|| natural_cmp(f.name(a), f.name(b))));
        dirs.sort_unstable_by(|a, b| natural_cmp(f.name(a), f.name(b)));
        (f.files, f.dirs) = (files, dirs);
        Ok(f)
    }
}

/// The threads that read the scan's folders: a pool of their own, so a hanging network mount blocks them and not
/// rayon's shared pool that sorts and filters (`None`: it could not be made, folders are read one by one).
fn read_pool() -> Option<&'static ThreadPool> {
    // Made on first use; one pool for every scan of the process.
    static POOL: OnceLock<Option<ThreadPool>> = OnceLock::new();
    POOL.get_or_init(|| {
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(MAX_READ_THREADS));
        ThreadPoolBuilder::new().num_threads(threads).thread_name(|i| format!("scan {i}")).build().ok()
    })
    .as_ref()
}

/// Reads the folders of `batch` (in parallel where possible), in its order; after a cancel the rest is left
/// unread.
fn read_batch(
    batch: &[(u32, LocalPath, u8)],
    reader: &dyn DirReader,
    show_hidden: bool,
    control: &Control,
) -> Vec<std::io::Result<Folder>> {
    let read = |(_, path, _): &(u32, LocalPath, u8)| {
        if control.is_cancelled() {
            return Ok(Folder::default());
        }
        Folder::read(reader, path, show_hidden)
    };
    match read_pool() {
        Some(pool) if batch.len() > 1 => pool.install(|| batch.par_iter().map(read).collect()),
        _ => batch.iter().map(read).collect(),
    }
}

/// Reads the subfolders `tops` of `root` (names of folders in `root`, as on disk) up to `limits`.
pub fn scan(
    root: &LocalPath,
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
        tree.push(&name.to_string_lossy(), raw, NONE, NodeKind::Folder { read: false }, 0, None);
    }
    tree.tops = tops.len() as u32;
    let mut queue = VecDeque::<(u32, LocalPath, u8)>::new();
    for (i, name) in tops.iter().enumerate() {
        let path = root.join(name.as_ref());
        if !limits.mounted_tops && volumes.mount_points.contains(path.as_path()) {
            tree.nodes[i].flags = Node::FOREIGN;
        } else {
            queue.push_back((i as u32, path, 1));
        }
    }
    while !queue.is_empty() {
        control.checkpoint()?;
        if tree.nodes.len() as u32 >= limits.max_nodes {
            break;
        }
        // A batch of the queue is read in parallel, then taken in in queue order: the same tree as reading one
        // folder after the other, and at most one batch read beyond the node budget.
        let batch: Vec<(u32, LocalPath, u8)> = queue.drain(..queue.len().min(BATCH)).collect();
        let reads = read_batch(&batch, reader, limits.show_hidden, control);
        for ((node, path, level), read) in batch.into_iter().zip(reads) {
            control.checkpoint()?;
            if tree.nodes.len() as u32 >= limits.max_nodes {
                break;
            }
            let folder = match read {
                Ok(folder) => folder,
                Err(e) => {
                    if e.kind() == std::io::ErrorKind::PermissionDenied {
                        tree.nodes[node as usize].flags |= Node::DENIED;
                    }
                    continue;
                }
            };
            let Folder { files, dirs, entries, hidden, .. } = &folder;
            let room = limits.max_nodes.saturating_sub(tree.nodes.len() as u32);
            let file_take = (files.len() as u32).min(limits.files_per_dir).min(room);
            let dir_take = (dirs.len() as u32).min(limits.dirs_per_dir).min(room - file_take);
            let first = tree.nodes.len() as u32;
            for e in &files[..file_take as usize] {
                let name = folder.name(e);
                let kind = NodeKind::File(FileClass::of(Ext::of_name(name).as_ref()));
                let child = tree.push(name, e.raw.as_deref(), node, kind, e.size, e.modified);
                tree.nodes[child as usize].flags = entry_flags(e);
            }
            for e in &dirs[..dir_take as usize] {
                let name = folder.name(e);
                let child = tree.push(name, e.raw.as_deref(), node, NodeKind::Folder { read: false }, 0, e.modified);
                let mut bits = entry_flags(e);
                if level < limits.levels {
                    let child_path = path.join(e.raw.as_deref().unwrap_or(OsStr::new(name)));
                    if !e.attrs.has(Attr::Reparse) && volumes.enters(reader, &child_path, e.attrs) {
                        queue.push_back((child, child_path, level + 1));
                    } else if bits & Node::LINK == 0 {
                        // Not a link, yet not entered: a mount point (or a volume mounted in a folder on Windows).
                        bits |= Node::FOREIGN;
                    }
                }
                tree.nodes[child as usize].flags = bits;
            }
            // Every file counts towards the folder's size, also those not placed.
            let bytes = files.iter().map(|e| e.size).sum::<u64>();
            let newest = files.iter().chain(dirs).map(|e| e.modified).max().flatten();
            let n = &mut tree.nodes[node as usize];
            n.kind = NodeKind::Folder { read: true };
            (n.first, n.files, n.dirs, n.entries) = (first, file_take, dir_take, *entries);
            (n.size, n.own, n.modified) = (bytes, bytes, n.modified.max(newest));
            n.complete = !hidden && dir_take as usize == dirs.len();
        }
    }
    tree.sum_up();
    Ok(tree)
}

/// The flags (`Node::HIDDEN` …) an entry's kind and attributes give.
fn entry_flags(e: &Entry) -> u8 {
    let hidden = if e.attrs.has(Attr::Hidden) { Node::HIDDEN } else { 0 };
    hidden | if e.kind.is_link() { Node::LINK } else { 0 }
}

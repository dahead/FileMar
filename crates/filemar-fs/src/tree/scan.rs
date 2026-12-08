//! The subfolder scan: the shown folder's subfolders read a few levels deep on a worker, breadth
//! first (near levels fill first; a batch of folders read in parallel, taken in in order), limited per folder and in
//! total, links and other file systems not entered. The result is one flat tree with all names in one string: a
//! folder's children are consecutive nodes, its files (largest first) before its folders (by name). Every folder also
//! sums the sizes and the newest change of everything read below it, so a view can show how big and how fresh it
//! is. Each name is stored a second time in lowercase, so searching the tree converts nothing per keystroke. Every node
//! keeps [`NodeFlags`] for what the FSN view shows beyond size and age: hidden, a link, a folder without access,
//! another file system.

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
use std::ops::Index;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// A node of a [`Tree`]: its position in [`Tree::nodes`]. It means nothing for another tree ([`super::remap`] finds
/// the nodes of an old tree in a new one).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(u32);

impl NodeId {
    pub const fn new(i: u32) -> NodeId {
        NodeId(i)
    }

    /// From a position in [`Tree::nodes`] (trees never hold more than `u32::MAX` nodes).
    pub const fn from_usize(i: usize) -> NodeId {
        NodeId(i as u32)
    }

    pub const fn as_u32(self) -> u32 {
        self.0
    }

    /// The position in [`Tree::nodes`], also used for side tables kept by node.
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// Consecutive nodes of a [`Tree`] (a folder's children, the tops), iterated in order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NodeRange {
    start: u32,
    end: u32,
}

impl NodeRange {
    const EMPTY: NodeRange = NodeRange { start: 0, end: 0 };

    pub fn len(&self) -> usize {
        (self.end - self.start) as usize
    }

    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }

    pub fn contains(&self, node: NodeId) -> bool {
        (self.start..self.end).contains(&node.0)
    }

    /// The `k`-th node of the range.
    pub fn nth_node(&self, k: usize) -> Option<NodeId> {
        let i = self.start.checked_add(u32::try_from(k).ok()?)?;
        (i < self.end).then_some(NodeId(i))
    }

    /// Where `node` is in the range.
    pub fn position(&self, node: NodeId) -> Option<usize> {
        self.contains(node).then(|| (node.0 - self.start) as usize)
    }
}

impl Iterator for NodeRange {
    type Item = NodeId;

    fn next(&mut self) -> Option<NodeId> {
        (self.start < self.end).then(|| {
            self.start += 1;
            NodeId(self.start - 1)
        })
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.len(), Some(self.len()))
    }
}

impl DoubleEndedIterator for NodeRange {
    fn next_back(&mut self) -> Option<NodeId> {
        (self.start < self.end).then(|| {
            self.end -= 1;
            NodeId(self.end)
        })
    }
}

impl ExactSizeIterator for NodeRange {}

/// One thing a node is beyond its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NodeFlag {
    /// A hidden item (only in the tree when hidden items are shown).
    Hidden,
    /// A symbolic link or junction (a folder one is not entered).
    Link,
    /// A folder that could not be read for lack of permission.
    Denied,
    /// A folder where another file system is mounted (another disk, a network share): not entered.
    Foreign,
}

impl NodeFlag {
    const fn bit(self) -> u8 {
        match self {
            NodeFlag::Hidden => 1,
            NodeFlag::Link => 2,
            NodeFlag::Denied => 4,
            NodeFlag::Foreign => 8,
        }
    }
}

/// The [`NodeFlag`]s of a node (and of a scene block, which adds those of the shown item).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct NodeFlags(u8);

impl NodeFlags {
    pub const NONE: NodeFlags = NodeFlags(0);

    /// The flags of an item: hidden, a link.
    pub fn of_item(hidden: bool, link: bool) -> NodeFlags {
        NodeFlags::NONE.with_if(NodeFlag::Hidden, hidden).with_if(NodeFlag::Link, link)
    }

    #[must_use]
    pub const fn with(self, flag: NodeFlag) -> NodeFlags {
        NodeFlags(self.0 | flag.bit())
    }

    #[must_use]
    pub const fn with_if(self, flag: NodeFlag, on: bool) -> NodeFlags {
        if on { self.with(flag) } else { self }
    }

    pub fn insert(&mut self, flag: NodeFlag) {
        *self = self.with(flag);
    }

    pub const fn has(self, flag: NodeFlag) -> bool {
        self.0 & flag.bit() != 0
    }

    /// The flags of both.
    #[must_use]
    pub const fn union(self, other: NodeFlags) -> NodeFlags {
        NodeFlags(self.0 | other.0)
    }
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
    /// A folder; `None` while its entries are not in the tree (below the levels read, not entered, unreadable).
    Folder(Option<Contents>),
}

/// What was read of a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contents {
    /// First child; then `files` files and `dirs` folders.
    pub first: NodeId,
    pub files: u32,
    pub dirs: u32,
    /// All its entries (the placed ones and those left out).
    pub entries: u32,
    /// Bytes of all its own files (also those not placed).
    pub own: u64,
    /// Its `size` is exact: it and every folder below were read whole, nothing hidden left out. Otherwise the size
    /// is a lower bound.
    pub complete: bool,
}

impl Contents {
    /// The children: files, then folders.
    pub fn children(&self) -> NodeRange {
        NodeRange { start: self.first.0, end: self.first.0 + self.files + self.dirs }
    }

    pub fn files(&self) -> NodeRange {
        NodeRange { start: self.first.0, end: self.first.0 + self.files }
    }

    pub fn folders(&self) -> NodeRange {
        NodeRange { start: self.first.0 + self.files, end: self.first.0 + self.files + self.dirs }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Node {
    /// Where its names are in [`Tree::names`].
    pub name: NameSpan,
    /// The folder it is in; `None` for a top (a subfolder of the shown folder).
    pub parent: Option<NodeId>,
    pub kind: NodeKind,
    /// Bytes of a file; of a folder, the sum of all files read in it and below (also those not placed).
    pub size: u64,
    /// Last write time of a file; of a folder, the newest of its own and of everything read below it (an unknown
    /// time is older than every known one).
    pub modified: Option<Timestamp>,
    pub flags: NodeFlags,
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
    pub fn is_folder(&self) -> bool {
        matches!(self.kind, NodeKind::Folder(_))
    }

    /// What was read of a folder.
    pub fn contents(&self) -> Option<&Contents> {
        match &self.kind {
            NodeKind::Folder(contents) => contents.as_ref(),
            NodeKind::File(_) => None,
        }
    }

    fn contents_mut(&mut self) -> Option<&mut Contents> {
        match &mut self.kind {
            NodeKind::Folder(contents) => contents.as_mut(),
            NodeKind::File(_) => None,
        }
    }

    /// A read folder's entries are in the tree.
    pub fn is_read(&self) -> bool {
        self.contents().is_some()
    }

    /// A read folder whose size is exact (see [`Contents::complete`]).
    pub fn is_complete(&self) -> bool {
        self.contents().is_some_and(|c| c.complete)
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

    /// Every node, in the order of [`Tree::nodes`].
    pub fn ids(&self) -> NodeRange {
        NodeRange { start: 0, end: self.nodes.len() as u32 }
    }

    pub fn get(&self, node: NodeId) -> Option<&Node> {
        self.nodes.get(node.index())
    }

    /// The shown folder's subfolders: the first nodes.
    pub fn tops(&self) -> NodeRange {
        NodeRange { start: 0, end: self.tops }
    }

    /// Node `node`, to change its values (a tree built from another one).
    pub(crate) fn node_mut(&mut self, node: NodeId) -> &mut Node {
        &mut self.nodes[node.index()]
    }

    pub(crate) fn set_tops(&mut self, tops: u32) {
        self.tops = tops;
    }

    pub fn name(&self, node: NodeId) -> &str {
        let n = &self[node].name;
        &self.names[n.start as usize..(n.start + n.len) as usize]
    }

    /// The name of `node` in lowercase (per character, as the listing lowercases names, so the filter's text
    /// matches it alike).
    pub fn lower(&self, node: NodeId) -> &str {
        let n = &self[node].name;
        let start = (n.start + n.len) as usize;
        &self.names[start..start + n.lower as usize]
    }

    /// The name of `node` on disk (differs from [`Tree::name`] only for names that are not valid Unicode).
    pub fn os_name(&self, node: NodeId) -> &OsStr {
        match self.raw_names.binary_search_by_key(&node.0, |(n, _)| *n) {
            Ok(pos) => &self.raw_names[pos].1,
            Err(_) => OsStr::new(self.name(node)),
        }
    }

    /// The children of `node`: files, then folders (none for a file or a folder not read).
    pub fn children(&self, node: NodeId) -> NodeRange {
        self[node].contents().map_or(NodeRange::EMPTY, Contents::children)
    }

    /// `node` and the folders above it, up to its top.
    pub fn ancestry(&self, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(Some(node), |&n| self[n].parent)
    }

    /// The path of `node` below `root` (the shown folder).
    pub fn path(&self, root: &Path, node: NodeId) -> PathBuf {
        let chain: Vec<NodeId> = self.ancestry(node).collect();
        let mut path = root.to_path_buf();
        for &n in chain.iter().rev() {
            path.push(self.os_name(n));
        }
        path
    }

    /// The node at `path` (below `root`, the shown folder), found by its names.
    pub fn find(&self, root: &Path, path: &Path) -> Option<NodeId> {
        let mut found = None;
        for part in path.strip_prefix(root).ok()?.iter() {
            let mut among = match found {
                None => self.tops(),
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
        let top_id = tree.push(&name, raw.then_some(top), None, NodeKind::Folder(None), 0, None);
        tree.tops = 1;
        for child in children {
            let (name, raw) = lossy(child);
            tree.push(&name, raw.then_some(child), Some(top_id), NodeKind::Folder(None), 0, None);
        }
        let dirs = tree.nodes.len() as u32 - 1;
        let contents = Contents { first: NodeId(1), files: 0, dirs, entries: dirs, own: 0, complete: false };
        tree.nodes[0].kind = NodeKind::Folder(Some(contents));
        tree
    }

    /// Adds a node; `raw` is the name on disk when `name` is a lossy copy of it.
    pub(crate) fn push(
        &mut self,
        name: &str,
        raw: Option<&OsStr>,
        parent: Option<NodeId>,
        kind: NodeKind,
        size: u64,
        modified: Option<Timestamp>,
    ) -> NodeId {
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
        let name = NameSpan { start: name_start, len: name.len() as u32, lower: lower_len };
        self.nodes.push(Node { name, parent, kind, size, modified, flags: NodeFlags::NONE });
        NodeId::from_usize(self.nodes.len() - 1)
    }

    /// Adds each folder's size and newest change to its parent's, deepest first (a child always comes after its
    /// parent), so a folder holds the totals of everything read below it.
    fn sum_up(&mut self) {
        for i in self.ids().rev() {
            let n = self[i];
            let Some(parent) = n.parent.filter(|_| n.is_folder()) else { continue };
            let p = &mut self.nodes[parent.index()];
            p.size += n.size;
            p.modified = p.modified.max(n.modified);
            if let Some(contents) = p.contents_mut() {
                contents.complete &= n.is_complete();
            }
        }
    }
}

impl Index<NodeId> for Tree {
    type Output = Node;

    fn index(&self, node: NodeId) -> &Node {
        &self.nodes[node.index()]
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
    batch: &[(NodeId, LocalPath, u8)],
    reader: &dyn DirReader,
    show_hidden: bool,
    control: &Control,
) -> Vec<std::io::Result<Folder>> {
    let read = |(_, path, _): &(NodeId, LocalPath, u8)| {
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

/// Reads `folder` itself as the tree's one top node, up to `limits`. A drive's root, which has no name in a folder
/// above it, is read under an empty name.
pub fn scan_one(
    folder: &LocalPath,
    reader: &dyn DirReader,
    limits: Limits,
    control: &Control,
) -> Result<Tree, Cancelled> {
    match (folder.folder(), folder.file_name()) {
        (Some(parent), Some(name)) => scan(&parent, &[name], reader, limits, control),
        _ => scan(folder, &[OsStr::new("")], reader, limits, control),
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
        tree.push(&name.to_string_lossy(), raw, None, NodeKind::Folder(None), 0, None);
    }
    tree.tops = tops.len() as u32;
    let mut queue = VecDeque::<(NodeId, LocalPath, u8)>::new();
    for (i, name) in tree.tops().zip(tops) {
        let path = root.join(name.as_ref());
        if !limits.mounted_tops && volumes.mount_points.contains(path.as_path()) {
            tree.nodes[i.index()].flags = NodeFlags::NONE.with(NodeFlag::Foreign);
        } else {
            queue.push_back((i, path, 1));
        }
    }
    while !queue.is_empty() {
        control.checkpoint()?;
        if tree.nodes.len() as u32 >= limits.max_nodes {
            break;
        }
        // A batch of the queue is read in parallel, then taken in in queue order: the same tree as reading one
        // folder after the other, and at most one batch read beyond the node budget.
        let batch: Vec<(NodeId, LocalPath, u8)> = queue.drain(..queue.len().min(BATCH)).collect();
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
                        tree.nodes[node.index()].flags.insert(NodeFlag::Denied);
                    }
                    continue;
                }
            };
            let Folder { files, dirs, entries, hidden, .. } = &folder;
            let room = limits.max_nodes.saturating_sub(tree.nodes.len() as u32);
            let file_take = (files.len() as u32).min(limits.files_per_dir).min(room);
            let dir_take = (dirs.len() as u32).min(limits.dirs_per_dir).min(room - file_take);
            let first = NodeId::from_usize(tree.nodes.len());
            for e in &files[..file_take as usize] {
                let name = folder.name(e);
                let kind = NodeKind::File(FileClass::of(Ext::of_name(name).as_ref()));
                let child = tree.push(name, e.raw.as_deref(), Some(node), kind, e.size, e.modified);
                tree.nodes[child.index()].flags = entry_flags(e);
            }
            for e in &dirs[..dir_take as usize] {
                let name = folder.name(e);
                let child = tree.push(name, e.raw.as_deref(), Some(node), NodeKind::Folder(None), 0, e.modified);
                let mut flags = entry_flags(e);
                if level < limits.levels {
                    let child_path = path.join(e.raw.as_deref().unwrap_or(OsStr::new(name)));
                    if !e.attrs.has(Attr::Reparse) && volumes.enters(reader, &child_path, e.attrs) {
                        queue.push_back((child, child_path, level + 1));
                    } else if !flags.has(NodeFlag::Link) {
                        // Not a link, yet not entered: a mount point (or a volume mounted in a folder on Windows).
                        flags.insert(NodeFlag::Foreign);
                    }
                }
                tree.nodes[child.index()].flags = flags;
            }
            // Every file counts towards the folder's size, also those not placed.
            let bytes = files.iter().map(|e| e.size).sum::<u64>();
            let newest = files.iter().chain(dirs).map(|e| e.modified).max().flatten();
            let complete = !hidden && dir_take as usize == dirs.len();
            let contents =
                Contents { first, files: file_take, dirs: dir_take, entries: *entries, own: bytes, complete };
            let n = &mut tree.nodes[node.index()];
            n.kind = NodeKind::Folder(Some(contents));
            (n.size, n.modified) = (bytes, n.modified.max(newest));
        }
    }
    tree.sum_up();
    Ok(tree)
}

/// The flags an entry's kind and attributes give.
fn entry_flags(e: &Entry) -> NodeFlags {
    NodeFlags::of_item(e.attrs.has(Attr::Hidden), e.kind.is_link())
}

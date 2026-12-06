//! Disk usage (Tools → Disk usage): a size tree of a folder, scanned on a worker, and the squarified treemap layout
//! that draws it. To bound memory on huge trees every folder keeps its subfolders but only its largest files; the
//! rest of its files are summed up in one "smaller files" node.

use crate::control::{Cancelled, Control};
use crate::listing::DirReader;
use crate::listing::{Attr, HardLinkId};
use crate::path::LocalPath;
use std::ffi::{OsStr, OsString};
use std::ops::{Index, IndexMut};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Files kept per folder (the largest ones).
pub const FILES_PER_FOLDER: usize = 24;
const PROGRESS_INTERVAL: Duration = Duration::from_millis(200);

/// A node of a [`UsageTree`]: its position in [`UsageTree::nodes`]. It means nothing for another tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UsageId(u32);

impl UsageId {
    /// The scanned folder itself.
    pub const ROOT: UsageId = UsageId(0);

    pub const fn new(i: u32) -> UsageId {
        UsageId(i)
    }

    /// From a position in [`UsageTree::nodes`] (trees never hold more than `u32::MAX` nodes).
    pub const fn from_usize(i: usize) -> UsageId {
        UsageId(i as u32)
    }

    pub const fn as_u32(self) -> u32 {
        self.0
    }

    /// The position in [`UsageTree::nodes`], also used for side tables kept by node.
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// The name of a file or folder in a usage tree: shown as text, and the name on disk where the text is not it (a
/// name that is not valid Unicode, shown with replacement characters).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeName {
    shown: String,
    raw: Option<Box<OsStr>>,
}

impl NodeName {
    pub fn new(name: &OsStr) -> NodeName {
        match name.to_str() {
            Some(text) => NodeName { shown: text.to_owned(), raw: None },
            None => NodeName { shown: name.to_string_lossy().into_owned(), raw: Some(name.into()) },
        }
    }

    pub fn from_os_string(name: OsString) -> NodeName {
        match name.into_string() {
            Ok(shown) => NodeName { shown, raw: None },
            Err(raw) => NodeName { shown: raw.to_string_lossy().into_owned(), raw: Some(raw.into_boxed_os_str()) },
        }
    }

    /// The name to show.
    pub fn as_str(&self) -> &str {
        &self.shown
    }

    /// The name on disk.
    pub fn os_name(&self) -> &OsStr {
        self.raw.as_deref().unwrap_or(OsStr::new(&self.shown))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeKind {
    /// The scanned folder, named by [`UsageTree::root`].
    Root,
    Folder(NodeName),
    File(NodeName),
    /// The files of a folder that were not kept, summed up (the node's `files` of them).
    SmallerFiles,
}

impl NodeKind {
    /// The root or a folder below it.
    pub fn is_folder(&self) -> bool {
        match self {
            NodeKind::Root | NodeKind::Folder(_) => true,
            NodeKind::File(_) | NodeKind::SmallerFiles => false,
        }
    }

    /// The name of a folder or file below the root.
    pub fn name(&self) -> Option<&NodeName> {
        match self {
            NodeKind::Folder(name) | NodeKind::File(name) => Some(name),
            NodeKind::Root | NodeKind::SmallerFiles => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Node {
    pub kind: NodeKind,
    /// Bytes of the node and everything below it.
    pub size: u64,
    /// Files below it (1 for a file).
    pub files: u64,
    /// The folder it is in; `None` for the root.
    pub parent: Option<UsageId>,
    /// Children, largest first.
    pub children: Vec<UsageId>,
}

impl Node {
    /// A node without children.
    pub fn leaf(kind: NodeKind, size: u64, files: u64, parent: Option<UsageId>) -> Node {
        Node { kind, size, files, parent, children: Vec::new() }
    }
}

/// The scanned tree; node [`UsageId::ROOT`] is the root folder, and every parent comes before its children.
#[derive(Clone, Debug, Default)]
pub struct UsageTree {
    pub root: PathBuf,
    pub nodes: Vec<Node>,
    /// Folders whose contents could not be read (they stand in the tree as empty).
    pub unreadable: u64,
}

impl UsageTree {
    /// A tree of the folder `root` with nothing in it yet.
    pub fn empty(root: PathBuf) -> UsageTree {
        UsageTree { root, nodes: vec![Node::leaf(NodeKind::Root, 0, 0, None)], unreadable: 0 }
    }

    /// Every node, in the order of [`UsageTree::nodes`].
    pub fn ids(&self) -> impl DoubleEndedIterator<Item = UsageId> + ExactSizeIterator + use<> {
        (0..self.nodes.len() as u32).map(UsageId)
    }

    pub fn get(&self, node: UsageId) -> Option<&Node> {
        self.nodes.get(node.index())
    }

    /// The path of `node`.
    pub fn path(&self, node: UsageId) -> PathBuf {
        let parts: Vec<&OsStr> =
            self.ancestry(node).filter_map(|n| self[n].kind.name()).map(NodeName::os_name).collect();
        let mut path = self.root.clone();
        path.extend(parts.iter().rev());
        path
    }

    /// `node` and the folders above it, up to the root.
    pub fn ancestry(&self, node: UsageId) -> impl Iterator<Item = UsageId> + '_ {
        std::iter::successors(Some(node), |&n| self[n].parent)
    }

    /// Adds `node` as the last child of its parent (or as the root); returns its id.
    pub fn push(&mut self, node: Node) -> UsageId {
        let id = UsageId::from_usize(self.nodes.len());
        if let Some(parent) = node.parent {
            self[parent].children.push(id);
        }
        self.nodes.push(node);
        id
    }
}

impl Index<UsageId> for UsageTree {
    type Output = Node;

    fn index(&self, node: UsageId) -> &Node {
        &self.nodes[node.index()]
    }
}

impl IndexMut<UsageId> for UsageTree {
    fn index_mut(&mut self, node: UsageId) -> &mut Node {
        &mut self.nodes[node.index()]
    }
}

/// Running totals while scanning.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScanProgress {
    pub bytes: u64,
    pub files: u64,
    pub folders: u64,
    /// Folders whose contents could not be read: the other totals leave them out.
    pub unreadable: u64,
}

/// Scans `root`; `progress` gets running totals about five times a second.
pub fn scan(
    root: &LocalPath,
    reader: &dyn DirReader,
    control: &Control,
    progress: &mut dyn FnMut(ScanProgress),
) -> Result<UsageTree, Cancelled> {
    let mut tree = UsageTree::empty(root.to_path_buf());
    let volumes = reader.volumes(root);
    let mut stack: Vec<(UsageId, LocalPath)> = vec![(UsageId::ROOT, root.clone())];
    let mut totals = ScanProgress::default();
    let mut last = Instant::now();
    let mut files: Vec<(OsString, u64)> = Vec::new();
    // Files with several names (hard links) seen so far: a later name adds no bytes.
    let mut linked: std::collections::HashSet<HardLinkId> = std::collections::HashSet::new();
    while let Some((index, dir)) = stack.pop() {
        control.checkpoint()?;
        files.clear();
        let (mut rest_size, mut rest_files) = (0u64, 0u64);
        let mut folders = Vec::new();
        // Unreadable folders count as empty (and are counted). Only folders and the largest files get a name (an
        // allocation).
        let read = reader.read_dir(&dir, &mut |name, meta| {
            if meta.kind.is_folder() {
                totals.folders += 1;
                // Links only where the platform enters them (cloud folders), never another file system.
                let plain = !meta.attrs.has(Attr::Reparse) && volumes.mount_points.is_empty();
                if plain || volumes.enters(reader, &dir.join(name), meta.attrs) {
                    folders.push(name.to_owned());
                }
                return;
            }
            let counted = meta.hard_link_id.is_none_or(|id| linked.insert(id));
            let size = if volumes.no_sizes || !counted { 0 } else { meta.size };
            totals.files += 1;
            totals.bytes += size;
            if files.len() < FILES_PER_FOLDER {
                files.push((name.to_owned(), size));
                return;
            }
            let (min_at, min) = files.iter().enumerate().map(|(i, f)| (i, f.1)).min_by_key(|f| f.1).unwrap_or((0, 0));
            // The smallest of the kept files and the new one: the smaller goes to the "smaller files".
            let dropped =
                if size > min { std::mem::replace(&mut files[min_at], (name.to_owned(), size)).1 } else { size };
            rest_size += dropped;
            rest_files += 1;
        });
        if read.is_err() {
            totals.unreadable += 1;
        }
        for (name, size) in files.drain(..) {
            let node = Node::leaf(NodeKind::File(NodeName::from_os_string(name)), size, 1, Some(index));
            let child = tree.push(node);
            add_up(&mut tree, child);
        }
        if rest_files > 0 {
            let child = tree.push(Node::leaf(NodeKind::SmallerFiles, rest_size, rest_files, Some(index)));
            add_up(&mut tree, child);
        }
        for name in folders {
            let path = dir.join(&name);
            let child = tree.push(Node::leaf(NodeKind::Folder(NodeName::from_os_string(name)), 0, 0, Some(index)));
            stack.push((child, path));
        }
        if last.elapsed() >= PROGRESS_INTERVAL {
            progress(totals);
            last = Instant::now();
        }
    }
    // Largest first everywhere.
    for i in tree.ids() {
        let mut children = std::mem::take(&mut tree[i].children);
        children.sort_unstable_by(|&a, &b| tree[b].size.cmp(&tree[a].size));
        tree[i].children = children;
    }
    tree.unreadable = totals.unreadable;
    Ok(tree)
}

/// Adds the size and file count of leaf `leaf` to all its ancestors.
fn add_up(tree: &mut UsageTree, leaf: UsageId) {
    let (size, files) = (tree[leaf].size, tree[leaf].files);
    let mut at = tree[leaf].parent;
    while let Some(p) = at {
        let node = &mut tree[p];
        node.size += size;
        node.files += files;
        at = node.parent;
    }
}

/// A rectangle of a treemap.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Squarified treemap (Bruls, Huizing, van Wijk): places `sizes` (largest first) into `area`, as close to squares
/// as possible. Returns one rectangle per size, in the same order; zero sizes get empty rectangles.
pub fn squarify(sizes: &[u64], area: Rect, out: &mut Vec<Rect>) {
    out.clear();
    out.resize(sizes.len(), Rect { width: 0.0, height: 0.0, ..area });
    let total: f64 = sizes.iter().map(|&s| s as f64).sum();
    if total <= 0.0 || area.width <= 0.0 || area.height <= 0.0 {
        return;
    }
    let scale = (area.width as f64 * area.height as f64) / total;
    let (mut x, mut y, mut w, mut h) =
        (f64::from(area.x), f64::from(area.y), f64::from(area.width), f64::from(area.height));
    let mut start = 0;
    while start < sizes.len() {
        let side = w.min(h);
        // Grow the row while the worst aspect ratio improves.
        let mut end = start + 1;
        let mut row_sum = sizes[start] as f64 * scale;
        let mut best = worst(sizes[start] as f64 * scale, sizes[start] as f64 * scale, row_sum, side);
        while end < sizes.len() {
            let a = sizes[end] as f64 * scale;
            let max = sizes[start] as f64 * scale;
            let ratio = worst(max, a, row_sum + a, side);
            if ratio > best {
                break;
            }
            best = ratio;
            row_sum += a;
            end += 1;
        }
        let thickness = if side > 0.0 { row_sum / side } else { 0.0 };
        let mut offset = 0.0;
        for (i, &s) in sizes.iter().enumerate().take(end).skip(start) {
            let length = if thickness > 0.0 { s as f64 * scale / thickness } else { 0.0 };
            let (along, across) = (length as f32, thickness as f32);
            out[i] = if w >= h {
                Rect { x: x as f32, y: (y + offset) as f32, width: across, height: along }
            } else {
                Rect { x: (x + offset) as f32, y: y as f32, width: along, height: across }
            };
            offset += length;
        }
        if w >= h {
            x += thickness;
            w -= thickness;
        } else {
            y += thickness;
            h -= thickness;
        }
        start = end;
    }
}

/// Worst aspect ratio of a row with largest area `max`, smallest `min` and total `sum` along `side`.
fn worst(max: f64, min: f64, sum: f64, side: f64) -> f64 {
    let s2 = side * side;
    let sum2 = sum * sum;
    (s2 * max / sum2).max(sum2 / (s2 * min.max(f64::MIN_POSITIVE)))
}

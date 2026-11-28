//! Disk usage (Tools → Disk usage): a size tree of a folder, scanned on a worker, and the squarified treemap layout
//! that draws it. To bound memory on huge trees every folder keeps its subfolders but only its largest files; the
//! rest of its files are summed up in one "smaller files" node.

use crate::control::{Cancelled, Control};
use crate::dir_reader::DirReader;
use crate::listing::{ATTR_DIRECTORY, ATTR_REPARSE};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Files kept per folder (the largest ones).
pub(crate) const FILES_PER_FOLDER: usize = 24;
const PROGRESS_INTERVAL: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Folder,
    File,
    /// The files of a folder that were not kept, summed up (`files` of them).
    SmallerFiles,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub name: String,
    /// The name on disk where `name` is not it (a name that is not valid Unicode, shown with replacement characters).
    pub raw: Option<Box<OsStr>>,
    pub kind: NodeKind,
    /// Bytes of the node and everything below it.
    pub size: u64,
    /// Files below it (1 for a file).
    pub files: u64,
    pub parent: u32,
    /// Children, largest first.
    pub children: Vec<u32>,
}

/// The scanned tree; node 0 is the root folder.
#[derive(Clone, Debug, Default)]
pub struct UsageTree {
    pub root: PathBuf,
    pub nodes: Vec<Node>,
}

impl UsageTree {
    /// The path of node `i`.
    pub fn path(&self, mut i: u32) -> PathBuf {
        let mut parts = Vec::new();
        while i != 0 {
            let node = &self.nodes[i as usize];
            parts.push(node.raw.as_deref().unwrap_or(OsStr::new(&node.name)));
            i = node.parent;
        }
        let mut path = self.root.clone();
        path.extend(parts.iter().rev());
        path
    }
}

/// Running totals while scanning.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScanProgress {
    pub bytes: u64,
    pub files: u64,
    pub folders: u64,
}

/// Scans `root`; `progress` gets running totals about five times a second.
pub fn scan(
    root: &Path,
    reader: &dyn DirReader,
    control: &Control,
    progress: &mut dyn FnMut(ScanProgress),
) -> Result<UsageTree, Cancelled> {
    let mut tree = UsageTree { root: root.to_path_buf(), nodes: Vec::new() };
    tree.nodes.push(Node {
        name: String::new(),
        raw: None,
        kind: NodeKind::Folder,
        size: 0,
        files: 0,
        parent: 0,
        children: Vec::new(),
    });
    let volumes = reader.volumes(root);
    let mut stack: Vec<(u32, PathBuf)> = vec![(0, root.to_path_buf())];
    let mut totals = ScanProgress::default();
    let mut last = Instant::now();
    let mut files: Vec<(OsString, u64)> = Vec::new();
    // Files with several names (hard links) seen so far: a later name adds no bytes.
    let mut linked: std::collections::HashSet<u64> = std::collections::HashSet::new();
    while let Some((index, dir)) = stack.pop() {
        control.checkpoint()?;
        files.clear();
        let (mut rest_size, mut rest_files) = (0u64, 0u64);
        let mut folders = Vec::new();
        // Unreadable folders count as empty. Only folders and the largest files get a name (an allocation).
        let _ = reader.read_dir(&dir, &mut |name, meta| {
            if meta.attrs & ATTR_DIRECTORY != 0 {
                totals.folders += 1;
                // Links only where the platform enters them (cloud folders), never another file system.
                let plain = meta.attrs & ATTR_REPARSE == 0 && volumes.mount_points.is_empty();
                if plain || volumes.enters(reader, &dir.join(name), meta.attrs) {
                    folders.push(name.to_owned());
                }
                return;
            }
            let counted = meta.hard_link_id == 0 || linked.insert(meta.hard_link_id);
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
        for (name, size) in files.drain(..) {
            let (name, raw) = node_name(name);
            let node = Node { name, raw, kind: NodeKind::File, size, files: 1, parent: index, children: Vec::new() };
            let child = push(&mut tree, index, node);
            add_up(&mut tree, child);
        }
        if rest_files > 0 {
            let node = Node {
                name: String::new(),
                raw: None,
                kind: NodeKind::SmallerFiles,
                size: rest_size,
                files: rest_files,
                parent: index,
                children: Vec::new(),
            };
            let child = push(&mut tree, index, node);
            add_up(&mut tree, child);
        }
        for name in folders {
            let path = dir.join(&name);
            let (name, raw) = node_name(name);
            let node =
                Node { name, raw, kind: NodeKind::Folder, size: 0, files: 0, parent: index, children: Vec::new() };
            let child = push(&mut tree, index, node);
            stack.push((child, path));
        }
        if last.elapsed() >= PROGRESS_INTERVAL {
            progress(totals);
            last = Instant::now();
        }
    }
    // Largest first everywhere.
    for i in 0..tree.nodes.len() {
        let mut children = std::mem::take(&mut tree.nodes[i].children);
        children.sort_unstable_by(|&a, &b| tree.nodes[b as usize].size.cmp(&tree.nodes[a as usize].size));
        tree.nodes[i].children = children;
    }
    Ok(tree)
}

/// The shown name of an item and, for a name that is not valid Unicode, the name on disk (kept for its path).
fn node_name(name: OsString) -> (String, Option<Box<OsStr>>) {
    match name.into_string() {
        Ok(name) => (name, None),
        Err(raw) => (raw.to_string_lossy().into_owned(), Some(raw.into_boxed_os_str())),
    }
}

fn push(tree: &mut UsageTree, parent: u32, node: Node) -> u32 {
    let index = tree.nodes.len() as u32;
    tree.nodes.push(node);
    tree.nodes[parent as usize].children.push(index);
    index
}

/// Adds the size and file count of leaf `i` to all its ancestors.
fn add_up(tree: &mut UsageTree, i: u32) {
    let (size, files) = (tree.nodes[i as usize].size, tree.nodes[i as usize].files);
    let mut p = tree.nodes[i as usize].parent;
    loop {
        let node = &mut tree.nodes[p as usize];
        node.size += size;
        node.files += files;
        if p == 0 {
            break;
        }
        p = node.parent;
    }
}

/// A rectangle (x, y, width, height).
pub type Rect = [f32; 4];

/// Squarified treemap (Bruls, Huizing, van Wijk): places `sizes` (largest first) into `area`, as close to squares
/// as possible. Returns one rectangle per size, in the same order; zero sizes get empty rectangles.
pub fn squarify(sizes: &[u64], area: Rect, out: &mut Vec<Rect>) {
    out.clear();
    out.resize(sizes.len(), [area[0], area[1], 0.0, 0.0]);
    let total: f64 = sizes.iter().map(|&s| s as f64).sum();
    if total <= 0.0 || area[2] <= 0.0 || area[3] <= 0.0 {
        return;
    }
    let scale = (area[2] as f64 * area[3] as f64) / total;
    let [mut x, mut y, mut w, mut h] = area.map(f64::from);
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
            out[i] = if w >= h {
                [x as f32, (y + offset) as f32, thickness as f32, length as f32]
            } else {
                [(x + offset) as f32, y as f32, length as f32, thickness as f32]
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

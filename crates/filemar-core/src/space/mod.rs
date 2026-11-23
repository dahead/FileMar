//! The space views (icicle, treemap, sunburst), UI-free: they draw one size tree of the tab's folder, a
//! [`UsageTree`] from the Disk usage scan (complete sizes of every folder, the largest files of each folder and the
//! rest summed up in one "smaller files" node, children largest first). [`Spans`] places every node along its
//! root's size, which the icicle lays out in rows ([`icicle`]); the treemap nests rectangles ([`treemap`]); paths find their nodes ([`node_of`]); folder colors
//! are inherited down the tree ([`folder_colors`]). A folder that is not scanned (a server folder, search results)
//! gets a flat tree of the list's items ([`flat`]).

pub mod icicle;
pub mod treemap;

use crate::disk_usage::{Node, NodeKind, UsageTree};
use crate::folder_colors::{FolderColors, Rgb};
use crate::scape::class::FileClass;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// No node (the tail standing for the smallest children of a folder, the parent of the root).
pub const NONE: u32 = u32::MAX;

/// Where every node lies along its root's size, as shares of it: node `i` covers `start[i]..start[i] + share[i]`,
/// a folder's children follow each other inside it in the tree's order (largest first). And how deep each node lies
/// below the root (the root: 0).
#[derive(Clone, Debug, Default)]
pub struct Spans {
    pub start: Vec<f64>,
    pub share: Vec<f64>,
    pub depth: Vec<u16>,
}

impl Spans {
    pub fn new(tree: &UsageTree) -> Spans {
        let n = tree.nodes.len();
        let mut s = Spans { start: vec![0.0; n], share: vec![0.0; n], depth: vec![0; n] };
        let Some(root) = tree.nodes.first() else { return s };
        let total = root.size as f64;
        s.share[0] = 1.0;
        // The scan adds a folder's children after the folder, so every parent is placed before its children.
        for i in 0..n {
            let (mut at, depth) = (s.start[i], s.depth[i].saturating_add(1));
            let children = &tree.nodes[i].children;
            for &c in children {
                let share = if total > 0.0 { tree.nodes[c as usize].size as f64 / total } else { 0.0 };
                let c = c as usize;
                (s.start[c], s.share[c], s.depth[c]) = (at, share, depth);
                at += share;
            }
            // An empty root: its children share it equally, so the folder's items still show.
            if total <= 0.0 && i == 0 && !children.is_empty() {
                let each = 1.0 / children.len() as f64;
                for (k, &c) in children.iter().enumerate() {
                    (s.start[c as usize], s.share[c as usize]) = (k as f64 * each, each);
                }
            }
        }
        s
    }

    pub fn end(&self, node: u32) -> f64 {
        self.start[node as usize] + self.share[node as usize]
    }
}

/// The name of `node` on disk.
pub fn os_name(tree: &UsageTree, node: u32) -> &OsStr {
    let n = &tree.nodes[node as usize];
    n.raw.as_deref().unwrap_or(OsStr::new(&n.name))
}

/// The class of a file node (`None` for a folder or the smaller files).
pub fn class(tree: &UsageTree, node: u32) -> Option<FileClass> {
    let n = &tree.nodes[node as usize];
    (n.kind == NodeKind::File).then(|| FileClass::of_name(&n.name))
}

/// The node of `path` (the root or a folder or file below it), if it is in the tree.
pub fn node_of(tree: &UsageTree, path: &Path) -> Option<u32> {
    node_with(tree, path.strip_prefix(&tree.root).ok()?, |a, b| a == b)
}

/// The node of the path `rest` below the root, its names compared with `eq`.
fn node_with(tree: &UsageTree, rest: &Path, eq: impl Fn(&OsStr, &OsStr) -> bool) -> Option<u32> {
    let mut node = 0u32;
    tree.nodes.first()?;
    for part in rest.iter() {
        let children = &tree.nodes[node as usize].children;
        node = children
            .iter()
            .copied()
            .find(|&c| tree.nodes[c as usize].kind != NodeKind::SmallerFiles && eq(os_name(tree, c), part))?;
    }
    Some(node)
}

/// Whether `node` lies below `top` (or is it).
pub fn is_below(tree: &UsageTree, mut node: u32, top: u32) -> bool {
    loop {
        if node == top {
            return true;
        }
        if node == 0 {
            return false;
        }
        node = tree.nodes[node as usize].parent;
    }
}

/// The deepest node both `a` and `b` lie below.
pub fn common_ancestor(tree: &UsageTree, spans: &Spans, mut a: u32, mut b: u32) -> u32 {
    let depth = |n: u32| spans.depth[n as usize];
    while depth(a) > depth(b) {
        a = tree.nodes[a as usize].parent;
    }
    while depth(b) > depth(a) {
        b = tree.nodes[b as usize].parent;
    }
    while a != b {
        (a, b) = (tree.nodes[a as usize].parent, tree.nodes[b as usize].parent);
    }
    a
}

/// The folder color of every node: the color set on it or inherited from the nearest colored folder above it (the
/// root's from above the root too).
pub fn folder_colors(tree: &UsageTree, colors: &FolderColors) -> Vec<Option<Rgb>> {
    let mut out = vec![None; tree.nodes.len()];
    if colors.is_empty() || out.is_empty() {
        return out;
    }
    out[0] = colors.inherited(&tree.root);
    // The colored paths are keys of the path case rule: their parts below the root are compared by it.
    let (case, skip) = (colors.case(), tree.root.components().count());
    for (path, color) in colors.below(&tree.root) {
        let rest: PathBuf = path.components().skip(skip).collect();
        if let Some(node) = node_with(tree, &rest, |a, b| case.os_eq(a, b)) {
            out[node as usize] = Some(color);
        }
    }
    // Parents come before their children: one pass hands every color down.
    for i in 1..out.len() {
        if out[i].is_none() {
            out[i] = out[tree.nodes[i].parent as usize];
        }
    }
    out
}

/// A flat tree of a folder's items that is not scanned: `(name, bytes, is folder)` each, largest first.
pub fn flat(root: PathBuf, items: impl Iterator<Item = (OsString, u64, bool)>) -> UsageTree {
    let mut tree = UsageTree { root, nodes: Vec::new() };
    let root = Node {
        name: String::new(),
        raw: None,
        kind: NodeKind::Folder,
        size: 0,
        files: 0,
        parent: 0,
        children: Vec::new(),
    };
    tree.nodes.push(root);
    let mut items: Vec<(OsString, u64, bool)> = items.collect();
    items.sort_by_key(|a| std::cmp::Reverse(a.1));
    for (name, size, folder) in items {
        let (name, raw) = match name.into_string() {
            Ok(name) => (name, None),
            Err(raw) => (raw.to_string_lossy().into_owned(), Some(raw.into_boxed_os_str())),
        };
        let kind = if folder { NodeKind::Folder } else { NodeKind::File };
        let files = u64::from(!folder);
        let index = tree.nodes.len() as u32;
        tree.nodes.push(Node { name, raw, kind, size, files, parent: 0, children: Vec::new() });
        tree.nodes[0].children.push(index);
        tree.nodes[0].size += size;
        tree.nodes[0].files += files;
    }
    tree
}

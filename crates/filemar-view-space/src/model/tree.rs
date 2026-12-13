//! The size tree of the space views: spans, node lookups, folder colors, flat trees.

use filemar_fs::listing::{Ext, ItemKind};
use filemar_fs::path::PathCase;
use filemar_fs::tree::FileClass;
use filemar_fs::usage::{Node, NodeKind, NodeName, UsageId, UsageTree};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The part of its folder's span a child of zero bytes gets, and the most all such children of one folder get
/// together (both as shares of the folder's span; folders with bytes only).
const ZERO_SHARE: f64 = 1e-6;
const ZERO_SHARE_ALL: f64 = 1e-3;

/// What a bar, an arc or a row stands for: a node, or the smallest children of a folder summed up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Piece {
    Node(UsageId),
    Tail(Tail),
}

impl Piece {
    /// The node, if it stands for one.
    pub(crate) fn node(self) -> Option<UsageId> {
        match self {
            Piece::Node(node) => Some(node),
            Piece::Tail(_) => None,
        }
    }

    /// The folder it lies in (`None` for the root).
    pub(crate) fn folder(self, tree: &UsageTree) -> Option<UsageId> {
        match self {
            Piece::Node(node) => tree.get(node)?.parent,
            Piece::Tail(tail) => Some(tail.parent),
        }
    }
}

/// The smallest children of `parent`, too narrow to draw one by one: those from `first` on in its children, which
/// come largest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tail {
    pub parent: UsageId,
    pub first: u32,
}

impl Tail {
    /// The children it stands for.
    pub(crate) fn children(self, tree: &UsageTree) -> &[UsageId] {
        let children = tree.get(self.parent).map_or(&[][..], |n| &n.children);
        children.get(self.first as usize..).unwrap_or_default()
    }
}

/// A stretch of the root's size, as shares of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Span {
    pub start: f64,
    pub end: f64,
}

impl Span {
    /// The stretch of `width` around `mid`.
    pub(crate) fn around(mid: f64, width: f64) -> Span {
        Span { start: mid - width / 2.0, end: mid + width / 2.0 }
    }

    pub(crate) fn width(self) -> f64 {
        self.end - self.start
    }

    pub(crate) fn mid(self) -> f64 {
        (self.start + self.end) / 2.0
    }

    /// The point at the share `along` of its width.
    pub(crate) fn at(self, along: f64) -> f64 {
        self.start + self.width() * along
    }

    pub(crate) fn shifted(self, by: f64) -> Span {
        Span { start: self.start + by, end: self.end + by }
    }

    /// Whether `other` lies inside it.
    pub(crate) fn holds(self, other: Span) -> bool {
        other.start >= self.start && other.end <= self.end
    }

    /// The stretch between this one and `to`, `t` of the way (0 to 1).
    pub(crate) fn toward(self, to: Span, t: f64) -> Span {
        let lerp = |a: f64, b: f64| a + (b - a) * t;
        Span { start: lerp(self.start, to.start), end: lerp(self.end, to.end) }
    }
}

/// A size tree as the charts draw it: the tree with its [`Spans`], made together so no chart ever looks a node up in
/// the spans of another tree or in none. It reads as the tree itself.
pub(crate) struct Chart {
    tree: Arc<UsageTree>,
    spans: Spans,
}

impl Chart {
    pub(crate) fn new(tree: Arc<UsageTree>) -> Chart {
        let spans = Spans::new(&tree);
        Chart { tree, spans }
    }

    pub(crate) fn spans(&self) -> &Spans {
        &self.spans
    }

    /// The tree alone (shared, for a worker that changes a copy of it).
    pub(crate) fn tree(&self) -> &Arc<UsageTree> {
        &self.tree
    }
}

impl std::ops::Deref for Chart {
    type Target = UsageTree;

    fn deref(&self) -> &UsageTree {
        &self.tree
    }
}

/// Where every node lies along its root's size, as shares of it: node `i` covers `start[i]..start[i] + share[i]`,
/// a folder's children follow each other inside it in the tree's order (largest first). And how deep each node lies
/// below the root (the root: 0).
#[derive(Clone, Debug, Default)]
pub(crate) struct Spans {
    pub start: Vec<f64>,
    pub share: Vec<f64>,
    pub depth: Vec<u16>,
}

impl Spans {
    pub(crate) fn new(tree: &UsageTree) -> Spans {
        let n = tree.nodes.len();
        let mut s = Spans { start: vec![0.0; n], share: vec![0.0; n], depth: vec![0; n] };
        if n == 0 {
            return s;
        }
        s.share[0] = 1.0;
        // The scan adds a folder's children after the folder, so every parent is placed before its children.
        for id in tree.ids() {
            let (node, i) = (&tree[id], id.index());
            let (mut at, depth, span) = (s.start[i], s.depth[i].saturating_add(1), s.share[i]);
            let count = node.children.len();
            if count == 0 {
                continue;
            }
            // Children of zero bytes still get a sliver, so a zoom into an empty folder shows its items: the
            // children of an empty folder share it equally, those of a folder with bytes a tiny part at its end.
            let zeros = node.children.iter().filter(|&&c| tree[c].size == 0).count();
            let (sliver, rest) = if node.size == 0 {
                (span / count as f64, 0.0)
            } else {
                let sliver = span * ZERO_SHARE.min(ZERO_SHARE_ALL / zeros.max(1) as f64);
                (sliver, span - sliver * zeros as f64)
            };
            for &c in &node.children {
                let size = tree[c].size;
                let share = if size == 0 { sliver } else { rest * size as f64 / node.size as f64 };
                let c = c.index();
                (s.start[c], s.share[c], s.depth[c]) = (at, share, depth);
                at += share;
            }
        }
        s
    }

    /// The stretch `node` covers.
    pub(crate) fn span(&self, node: UsageId) -> Span {
        let start = self.start[node.index()];
        Span { start, end: start + self.share[node.index()] }
    }

    /// The window that shows `node` whole (never empty, so it can be mapped onto a width).
    pub(crate) fn window(&self, node: UsageId) -> Span {
        let start = self.start[node.index()];
        Span { start, end: start + self.share[node.index()].max(f64::MIN_POSITIVE) }
    }

    /// How deep `node` lies below the root (0 for a node the tree does not hold).
    pub(crate) fn depth(&self, node: UsageId) -> u16 {
        self.depth.get(node.index()).copied().unwrap_or(0)
    }
}

/// The name of `node` on disk (empty for the root and the smaller files).
pub(crate) fn os_name(tree: &UsageTree, node: UsageId) -> &OsStr {
    tree[node].kind.name().map_or(OsStr::new(""), NodeName::os_name)
}

/// The class of a file node (`None` for a folder or the smaller files).
pub(crate) fn class(tree: &UsageTree, node: UsageId) -> Option<FileClass> {
    match &tree[node].kind {
        NodeKind::File(name) => Some(FileClass::of(Ext::of_name(name.as_str()).as_ref())),
        NodeKind::Root | NodeKind::Folder(_) | NodeKind::SmallerFiles => None,
    }
}

/// The node of `path` (the root or a folder or file below it), if it is in the tree.
pub(crate) fn node_of(tree: &UsageTree, path: &Path) -> Option<UsageId> {
    node_with(tree, path.strip_prefix(&tree.root).ok()?, |a, b| a == b)
}

/// The node of the path `rest` below the root, its names compared with `eq`.
fn node_with(tree: &UsageTree, rest: &Path, eq: impl Fn(&OsStr, &OsStr) -> bool) -> Option<UsageId> {
    let mut node = UsageId::ROOT;
    tree.nodes.first()?;
    for part in rest.iter() {
        let children = &tree[node].children;
        node = children
            .iter()
            .copied()
            .find(|&c| !matches!(tree[c].kind, NodeKind::SmallerFiles) && eq(os_name(tree, c), part))?;
    }
    Some(node)
}

/// Whether `node` lies below `top` (or is it).
pub(crate) fn is_below(tree: &UsageTree, node: UsageId, top: UsageId) -> bool {
    tree.ancestry(node).any(|n| n == top)
}

/// The deepest node both `a` and `b` lie below.
pub(crate) fn common_ancestor(tree: &UsageTree, spans: &Spans, mut a: UsageId, mut b: UsageId) -> UsageId {
    let depth = |n: UsageId| spans.depth[n.index()];
    let up = |n: UsageId| tree[n].parent.unwrap_or(UsageId::ROOT);
    while depth(a) > depth(b) {
        a = up(a);
    }
    while depth(b) > depth(a) {
        b = up(b);
    }
    while a != b {
        (a, b) = (up(a), up(b));
    }
    a
}

/// The folder color of every node: the color set on it or inherited from the nearest colored folder above it. The
/// caller hands the colors in as data: `at_root` is the root's own or inherited color, `below` the colored folders
/// strictly below the root as (path key, color) in the form of the path case rule `case`, whose parts are compared by
/// it. `C` is whatever the caller colors with; the scene does not know where colors come from.
pub(crate) fn folder_colors<'a, C: Copy>(
    tree: &UsageTree,
    at_root: Option<C>,
    below: impl IntoIterator<Item = (&'a Path, C)>,
    case: PathCase,
) -> Vec<Option<C>> {
    let mut out = vec![None; tree.nodes.len()];
    if out.is_empty() {
        return out;
    }
    out[0] = at_root;
    let skip = tree.root.components().count();
    for (path, color) in below {
        let rest: PathBuf = path.components().skip(skip).collect();
        if let Some(node) = node_with(tree, &rest, |a, b| case.os_eq(a, b)) {
            out[node.index()] = Some(color);
        }
    }
    // Parents come before their children: one pass hands every color down.
    for id in tree.ids().skip(1) {
        if out[id.index()].is_none() {
            out[id.index()] = tree[id].parent.and_then(|p| out[p.index()]);
        }
    }
    out
}

/// One item of a folder that is not scanned.
pub(crate) struct FlatItem {
    pub name: OsString,
    pub size: u64,
    pub kind: ItemKind,
}

/// A flat tree of a folder's items that is not scanned, given largest first, each with what the caller knows it by:
/// the tree, and the node of each item.
pub(crate) fn flat<T>(root: PathBuf, items: impl Iterator<Item = (T, FlatItem)>) -> (UsageTree, Vec<(UsageId, T)>) {
    let mut tree = UsageTree::empty(root);
    let mut nodes = Vec::new();
    for (key, FlatItem { name, size, kind }) in items {
        let name = NodeName::from_os_string(name);
        let (kind, files) = if kind.is_folder() { (NodeKind::Folder(name), 0) } else { (NodeKind::File(name), 1) };
        nodes.push((tree.push(Node::leaf(kind, size, files, Some(UsageId::ROOT))), key));
        tree[UsageId::ROOT].size += size;
        tree[UsageId::ROOT].files += files;
    }
    (tree, nodes)
}

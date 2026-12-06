//! The size tree of the space views: spans, node lookups, folder colors, flat trees.

use filemar_fs::listing::Ext;
use filemar_fs::path::PathCase;
use filemar_fs::tree::FileClass;
use filemar_fs::usage::{Node, NodeKind, NodeName, UsageId, UsageTree};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// The part of its folder's span a child of zero bytes gets, and the most all such children of one folder get
/// together (both as shares of the folder's span; folders with bytes only).
const ZERO_SHARE: f64 = 1e-6;
const ZERO_SHARE_ALL: f64 = 1e-3;

/// No node (the tail standing for the smallest children of a folder, the parent of the root).
pub(crate) const NONE: UsageId = UsageId::new(u32::MAX);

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

    pub(crate) fn end(&self, node: UsageId) -> f64 {
        self.start[node.index()] + self.share[node.index()]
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

/// A flat tree of a folder's items that is not scanned: `(name, bytes, is folder)` each, given largest first, so
/// node `k` is the `k`-th item (from 1).
pub(crate) fn flat(root: PathBuf, items: impl Iterator<Item = (OsString, u64, bool)>) -> UsageTree {
    let mut tree = UsageTree::empty(root);
    for (name, size, folder) in items {
        let name = NodeName::from_os_string(name);
        let kind = if folder { NodeKind::Folder(name) } else { NodeKind::File(name) };
        let files = u64::from(!folder);
        tree.push(Node::leaf(kind, size, files, Some(UsageId::ROOT)));
        tree[UsageId::ROOT].size += size;
        tree[UsageId::ROOT].files += files;
    }
    tree
}

//! Brings one folder of a size tree up to date with its items as a listing holds them (after the watcher saw a
//! change there), without scanning it all again: subfolders keep their scanned subtrees by name, new subfolders are
//! scanned on their own (`scan_new`; one it does not enter is left out, as the scan leaves it), gone ones leave, and
//! the files are kept as the scan keeps them (the largest
//! [`FILES_PER_FOLDER`], the rest summed up in one "smaller files" node). The sizes of the folder and of every
//! folder above it change by the difference, and the children of each are sorted largest first again. The nodes
//! of the folder's old files are reused; gone subfolders stay in the node list unreachable, until the next scan.

use filemar_fs::listing::{Attrs, ItemMeta};
use filemar_fs::usage::{FILES_PER_FOLDER, Node, NodeKind, NodeName, UsageId, UsageTree};
use std::collections::HashMap;
use std::ffi::OsStr;

/// Replaces the children of `folder` with `items` (name and metadata each); `scan_new` scans a subfolder that is
/// not in the tree yet (name, attributes), `None` where it is not entered.
pub(crate) fn patch_level<'a>(
    tree: &mut UsageTree,
    folder: UsageId,
    items: impl Iterator<Item = (&'a OsStr, ItemMeta)>,
    scan_new: &mut dyn FnMut(&OsStr, Attrs) -> Option<UsageTree>,
) {
    let Some(old) = tree.get(folder) else { return };
    let (old_size, old_files) = (old.size, old.files);
    let old_children = std::mem::take(&mut tree[folder].children);
    let mut folders: HashMap<Box<OsStr>, UsageId> = HashMap::new();
    let mut free = Vec::new();
    for &c in &old_children {
        match &tree[c].kind {
            NodeKind::Root | NodeKind::Folder(_) => _ = folders.insert(super::os_name(tree, c).into(), c),
            NodeKind::File(_) | NodeKind::SmallerFiles => free.push(c),
        }
    }
    let mut children = Vec::new();
    let mut files: Vec<(&OsStr, u64)> = Vec::new();
    for (name, meta) in items {
        if !meta.kind.is_folder() {
            files.push((name, meta.size));
            continue;
        }
        if let Some(node) = folders.remove(name) {
            children.push(node);
        } else if let Some(node) = scan_new(name, meta.attrs).and_then(|sub| graft(tree, &mut free, folder, name, sub))
        {
            children.push(node);
        }
    }
    files.sort_unstable_by_key(|f| std::cmp::Reverse(f.1));
    let keep = files.len().min(FILES_PER_FOLDER);
    for &(name, size) in &files[..keep] {
        let n = Node::leaf(NodeKind::File(NodeName::new(name)), size, 1, Some(folder));
        children.push(put(tree, &mut free, n));
    }
    if files.len() > keep {
        let rest = &files[keep..];
        let size = rest.iter().map(|f| f.1).sum();
        let n = Node::leaf(NodeKind::SmallerFiles, size, rest.len() as u64, Some(folder));
        children.push(put(tree, &mut free, n));
    }
    let size = children.iter().map(|&c| tree[c].size).sum::<u64>();
    let count = children.iter().map(|&c| tree[c].files).sum::<u64>();
    let f = &mut tree[folder];
    (f.size, f.files, f.children) = (size, count, children);
    // The folder and every folder above it: the difference added, the children sorted again.
    let mut at = Some(folder);
    while let Some(id) = at {
        let mut kids = std::mem::take(&mut tree[id].children);
        kids.sort_by(|&a, &b| tree[b].size.cmp(&tree[a].size));
        let n = &mut tree[id];
        n.children = kids;
        if id != folder {
            n.size = (n.size + size).saturating_sub(old_size);
            n.files = (n.files + count).saturating_sub(old_files);
        }
        at = n.parent;
    }
}

/// Hangs the scanned tree `sub` of the subfolder `name` into `folder`; returns the subfolder's node. Its nodes go
/// after every other, so parents still come before their children.
fn graft(
    tree: &mut UsageTree,
    free: &mut Vec<UsageId>,
    folder: UsageId,
    name: &OsStr,
    sub: UsageTree,
) -> Option<UsageId> {
    let mut nodes = sub.nodes.into_iter();
    let top = nodes.next()?;
    let head = Node::leaf(NodeKind::Folder(NodeName::new(name)), top.size, top.files, Some(folder));
    let at = put(tree, free, head);
    // Sub node `k` (from 1) lands at `base + k - 1`; the sub root is `at`.
    let base = tree.nodes.len() as u32;
    let map = |k: UsageId| if k == UsageId::ROOT { at } else { UsageId::new(base + k.as_u32() - 1) };
    tree[at].children = top.children.iter().map(|&c| map(c)).collect();
    for mut n in nodes {
        n.parent = n.parent.map(map);
        for c in &mut n.children {
            *c = map(*c);
        }
        tree.nodes.push(n);
    }
    Some(at)
}

/// Puts `node` into a free slot (a node of the folder's old files), else at the end; returns its index.
fn put(tree: &mut UsageTree, free: &mut Vec<UsageId>, node: Node) -> UsageId {
    match free.pop() {
        Some(slot) => {
            tree[slot] = node;
            slot
        }
        None => {
            tree.nodes.push(node);
            UsageId::from_usize(tree.nodes.len() - 1)
        }
    }
}

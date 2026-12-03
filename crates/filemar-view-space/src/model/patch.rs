//! Brings one folder of a size tree up to date with its items as a listing holds them (after the watcher saw a
//! change there), without scanning it all again: subfolders keep their scanned subtrees by name, new subfolders are
//! scanned on their own (`scan_new`; one it does not enter is left out, as the scan leaves it), gone ones leave, and
//! the files are kept as the scan keeps them (the largest
//! [`FILES_PER_FOLDER`], the rest summed up in one "smaller files" node). The sizes of the folder and of every
//! folder above it change by the difference, and the children of each are sorted largest first again. The nodes
//! of the folder's old files are reused; gone subfolders stay in the node list unreachable, until the next scan.

use filemar_fs::listing::{Attrs, ItemMeta};
use filemar_fs::usage::{FILES_PER_FOLDER, Node, NodeKind, UsageTree};
use std::collections::HashMap;
use std::ffi::OsStr;

/// Replaces the children of `folder` with `items` (name and metadata each); `scan_new` scans a subfolder that is
/// not in the tree yet (name, attributes), `None` where it is not entered.
pub(crate) fn patch_level<'a>(
    tree: &mut UsageTree,
    folder: u32,
    items: impl Iterator<Item = (&'a OsStr, ItemMeta)>,
    scan_new: &mut dyn FnMut(&OsStr, Attrs) -> Option<UsageTree>,
) {
    let Some(old) = tree.nodes.get(folder as usize) else { return };
    let (old_size, old_files) = (old.size, old.files);
    let old_children = std::mem::take(&mut tree.nodes[folder as usize].children);
    let mut folders: HashMap<Box<OsStr>, u32> = HashMap::new();
    let mut free = Vec::new();
    for &c in &old_children {
        match tree.nodes[c as usize].kind {
            NodeKind::Folder => _ = folders.insert(super::os_name(tree, c).into(), c),
            NodeKind::File | NodeKind::SmallerFiles => free.push(c),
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
        let (name, raw) = node_name(name);
        let n = Node { name, raw, kind: NodeKind::File, size, files: 1, parent: folder, children: Vec::new() };
        children.push(put(tree, &mut free, n));
    }
    if files.len() > keep {
        let rest = &files[keep..];
        let n = Node {
            name: String::new(),
            raw: None,
            kind: NodeKind::SmallerFiles,
            size: rest.iter().map(|f| f.1).sum(),
            files: rest.len() as u64,
            parent: folder,
            children: Vec::new(),
        };
        children.push(put(tree, &mut free, n));
    }
    let size = children.iter().map(|&c| tree.nodes[c as usize].size).sum::<u64>();
    let count = children.iter().map(|&c| tree.nodes[c as usize].files).sum::<u64>();
    let f = &mut tree.nodes[folder as usize];
    (f.size, f.files, f.children) = (size, count, children);
    // The folder and every folder above it: the difference added, the children sorted again.
    let mut at = folder;
    loop {
        let mut kids = std::mem::take(&mut tree.nodes[at as usize].children);
        kids.sort_by(|&a, &b| tree.nodes[b as usize].size.cmp(&tree.nodes[a as usize].size));
        let n = &mut tree.nodes[at as usize];
        n.children = kids;
        if at != folder {
            n.size = (n.size + size).saturating_sub(old_size);
            n.files = (n.files + count).saturating_sub(old_files);
        }
        if at == 0 {
            break;
        }
        at = n.parent;
    }
}

/// Hangs the scanned tree `sub` of the subfolder `name` into `folder`; returns the subfolder's node. Its nodes go
/// after every other, so parents still come before their children.
fn graft(tree: &mut UsageTree, free: &mut Vec<u32>, folder: u32, name: &OsStr, sub: UsageTree) -> Option<u32> {
    let mut nodes = sub.nodes.into_iter();
    let top = nodes.next()?;
    let (name, raw) = node_name(name);
    let head = Node { name, raw, parent: folder, children: Vec::new(), ..top };
    let at = put(tree, free, head);
    // Sub node `k` (from 1) lands at `base + k - 1`; sub node 0 is `at`.
    let base = tree.nodes.len() as u32;
    let map = |k: u32| if k == 0 { at } else { base + k - 1 };
    tree.nodes[at as usize].children = top.children.iter().map(|&c| map(c)).collect();
    for mut n in nodes {
        n.parent = map(n.parent);
        for c in &mut n.children {
            *c = map(*c);
        }
        tree.nodes.push(n);
    }
    Some(at)
}

/// Puts `node` into a free slot (a node of the folder's old files), else at the end; returns its index.
fn put(tree: &mut UsageTree, free: &mut Vec<u32>, node: Node) -> u32 {
    match free.pop() {
        Some(slot) => {
            tree.nodes[slot as usize] = node;
            slot
        }
        None => {
            tree.nodes.push(node);
            (tree.nodes.len() - 1) as u32
        }
    }
}

fn node_name(name: &OsStr) -> (String, Option<Box<OsStr>>) {
    match name.to_str() {
        Some(name) => (name.to_owned(), None),
        None => (name.to_string_lossy().into_owned(), Some(name.into())),
    }
}

//! A tree changing under a view that stays (the metro map's): the watcher's changes of one folder grafted onto the tree
//! read before ([`with_changes`]: a removed subfolder goes with everything below it, a new one comes as a folder not
//! read yet, in the scan's order by name), and the nodes of an old tree found again in a new one by their names
//! ([`remap`]), so a view keeps what it unfolded, picked and focused and glides from the old layout to the new one.

use super::scan::{Contents, NodeId, NodeKind, Tree};
use crate::listing::natural_cmp;
use std::borrow::Cow;
use std::collections::VecDeque;
use std::ffi::OsStr;

/// A subfolder of the changed folder in the new tree: one of the old tree's nodes, or a new name.
#[derive(Clone, Copy)]
enum Kid<'a> {
    Old(NodeId),
    New(&'a OsStr),
}

/// Copies node `old` of `tree` into `out` below `parent` (its children are added by the caller, who also sets where
/// they are).
fn copy(tree: &Tree, out: &mut Tree, old: NodeId, parent: Option<NodeId>) -> NodeId {
    let n = tree[old];
    let (name, os) = (tree.name(old), tree.os_name(old));
    let raw = (os != OsStr::new(name)).then_some(os);
    let new = out.push(name, raw, parent, n.kind, n.size, n.modified);
    out.node_mut(new).flags = n.flags;
    new
}

/// `tree` with the subfolders `removed` of folder `node` taken out and the subfolders `added` put in (a name in both
/// comes again as a new folder). Nodes keep their order: breadth first, a folder's files before its folders.
pub fn with_changes(tree: &Tree, node: NodeId, removed: &[&OsStr], added: &[&OsStr]) -> Tree {
    let mut out = Tree::default();
    let len = tree.nodes().len();
    out.set_tops(tree.tops().len().min(len) as u32);
    let mut queue = VecDeque::new();
    for top in out.tops() {
        let new = copy(tree, &mut out, top, None);
        queue.push_back((top, new));
    }
    let mut kids: Vec<Kid> = Vec::new();
    fn name<'a>(tree: &'a Tree, k: &Kid<'a>) -> Cow<'a, str> {
        match *k {
            Kid::Old(c) => Cow::Borrowed(tree.name(c)),
            Kid::New(n) => n.to_string_lossy(),
        }
    }
    while let Some((old, new)) = queue.pop_front() {
        let o = tree[old].contents().copied();
        let first = NodeId::from_usize(out.nodes().len());
        for c in o.map(|o| o.files()).unwrap_or_default() {
            copy(tree, &mut out, c, Some(new));
        }
        let dirs = o.map(|o| o.folders()).unwrap_or_default();
        kids.clear();
        if old == node {
            kids.extend(dirs.filter(|&c| !removed.contains(&tree.os_name(c))).map(Kid::Old));
            let kept = kids.len();
            for &a in added {
                if !kids[..kept].iter().any(|k| matches!(*k, Kid::Old(c) if tree.os_name(c) == a)) {
                    kids.push(Kid::New(a));
                }
            }
            kids.sort_by(|a, b| natural_cmp(&name(tree, a), &name(tree, b)));
        } else {
            kids.extend(dirs.map(Kid::Old));
        }
        for k in &kids {
            match *k {
                Kid::Old(c) => {
                    let n = copy(tree, &mut out, c, Some(new));
                    queue.push_back((c, n));
                }
                Kid::New(os) => {
                    let lossy = os.to_string_lossy();
                    let raw = os.to_str().is_none().then_some(os);
                    out.push(&lossy, raw, Some(new), NodeKind::Folder(None), 0, None);
                }
            }
        }
        let dirs = kids.len() as u32;
        let contents = match o {
            Some(o) => {
                let entries = if old == node { (o.entries + dirs).saturating_sub(o.dirs) } else { o.entries };
                Some(Contents { first, dirs, entries, ..o })
            }
            // A folder not read that got subfolders: what the watcher saw is all that is known of it.
            None if dirs > 0 => Some(Contents { first, files: 0, dirs, entries: dirs, own: 0, complete: false }),
            None => None,
        };
        if let NodeKind::Folder(c) = &mut out.node_mut(new).kind {
            *c = contents;
        }
    }
    out
}

/// The node of `new` that stands for each node of `old`, by the old node's position (found by its names from the
/// top; `None`: gone).
pub fn remap(old: &Tree, new: &Tree) -> Vec<Option<NodeId>> {
    let mut map: Vec<Option<NodeId>> = vec![None; old.nodes().len()];
    for i in old.ids() {
        let mut among = match old[i].parent {
            None => new.tops(),
            Some(p) => match map[p.index()] {
                Some(p) => new.children(p),
                None => continue,
            },
        };
        let name = old.os_name(i);
        map[i.index()] = among.find(|&c| new.os_name(c) == name);
    }
    map
}

//! The metro map's tree changing under a map that stays: the watcher's changes of one folder grafted onto the tree
//! read before ([`with_changes`]: a removed subfolder goes with everything below it, a new one comes as a folder not
//! read yet, in the scan's order by name), and the nodes of an old tree found again in a new one by their names
//! ([`remap`]), so the map keeps what it unfolded, picked and focused and glides from the old layout to the new one.

use crate::listing::sort::natural_cmp;
use crate::scape::scan::{NONE, NodeKind, Tree};
use std::borrow::Cow;
use std::collections::VecDeque;
use std::ffi::OsStr;

/// A subfolder of the changed folder in the new tree: one of the old tree's nodes, or a new name.
#[derive(Clone, Copy)]
enum Kid<'a> {
    Old(u32),
    New(&'a OsStr),
}

/// Copies node `old` of `tree` into `out` below `parent` (its children are added by the caller).
fn copy(tree: &Tree, out: &mut Tree, old: u32, parent: u32) -> u32 {
    let n = tree.nodes()[old as usize];
    let (name, os) = (tree.name(old), tree.os_name(old));
    let raw = (os != OsStr::new(name)).then_some(os);
    let new = out.push(name, raw, parent, n.kind, n.size, n.modified);
    let m = out.node_mut(new);
    (m.own, m.complete, m.entries, m.flags) = (n.own, n.complete, n.entries, n.flags);
    new
}

/// `tree` with the subfolders `removed` of folder `node` taken out and the subfolders `added` put in (a name in both
/// comes again as a new folder). Nodes keep their order: breadth first, a folder's files before its folders.
pub fn with_changes(tree: &Tree, node: u32, removed: &[&OsStr], added: &[&OsStr]) -> Tree {
    let mut out = Tree::default();
    let len = tree.nodes().len() as u32;
    out.set_tops(tree.tops().min(len));
    let mut queue = VecDeque::new();
    for top in 0..out.tops() {
        let new = copy(tree, &mut out, top, NONE);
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
        let o = tree.nodes()[old as usize];
        let first = out.nodes().len() as u32;
        for c in o.first..o.first + o.files {
            copy(tree, &mut out, c, new);
        }
        let dirs = o.first + o.files..o.first + o.files + o.dirs;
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
                    let n = copy(tree, &mut out, c, new);
                    queue.push_back((c, n));
                }
                Kid::New(os) => {
                    let lossy = os.to_string_lossy();
                    let raw = os.to_str().is_none().then_some(os);
                    out.push(&lossy, raw, new, NodeKind::Folder { read: false }, 0, 0);
                }
            }
        }
        let m = out.node_mut(new);
        (m.first, m.files, m.dirs) = (first, o.files, kids.len() as u32);
        if old == node {
            m.entries = (m.entries + m.dirs).saturating_sub(o.dirs);
        }
    }
    out
}

/// The node of `new` that stands for each node of `old` (found by its names from the top; `NONE`: gone).
pub fn remap(old: &Tree, new: &Tree) -> Vec<u32> {
    let mut map = vec![NONE; old.nodes().len()];
    let tops = 0..new.tops().min(new.nodes().len() as u32);
    for i in 0..old.nodes().len() {
        let parent = old.nodes()[i].parent;
        let mut among = match parent {
            NONE => tops.clone(),
            p if map[p as usize] == NONE => continue,
            p => new.children(map[p as usize]),
        };
        let name = old.os_name(i as u32);
        map[i] = among.find(|&c| new.os_name(c) == name).unwrap_or(NONE);
    }
    map
}

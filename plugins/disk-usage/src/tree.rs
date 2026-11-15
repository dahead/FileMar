//! The size tree of a scanned folder. To bound memory on huge trees every folder keeps its subfolders but only its
//! largest files; the rest of its files are summed up in one "smaller files" node.

use std::path::{Component, Path, PathBuf};

/// Files kept per folder (the largest ones).
pub const FILES_PER_FOLDER: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Folder,
    File,
    /// The files of a folder that were not kept, summed up (`files` of them).
    SmallerFiles,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub name: Box<str>,
    pub kind: Kind,
    /// Bytes of the node and everything below it.
    pub size: u64,
    /// Files below it (1 for a file).
    pub files: u64,
    pub parent: u32,
    /// Children, largest first once the scan is done.
    pub children: Vec<u32>,
}

/// The scanned tree; node 0 is the root folder.
#[derive(Clone, Debug)]
pub struct Tree {
    pub root: PathBuf,
    pub nodes: Vec<Node>,
    /// Folders below the root (counted by [`Tree::sort`]).
    pub folders: u64,
}

impl Tree {
    pub fn new(root: PathBuf) -> Tree {
        let top = Node { name: "".into(), kind: Kind::Folder, size: 0, files: 0, parent: 0, children: Vec::new() };
        Tree { root, nodes: vec![top], folders: 0 }
    }

    /// The path of node `i`.
    pub fn path(&self, mut i: u32) -> PathBuf {
        let mut parts = Vec::new();
        while i != 0 {
            let node = &self.nodes[i as usize];
            parts.push(&*node.name);
            i = node.parent;
        }
        let mut path = self.root.clone();
        path.extend(parts.iter().rev());
        path
    }

    /// The folder node of `folder`, which lies in the root or below it; `None` when it is not in the tree.
    pub fn find(&self, folder: &Path) -> Option<u32> {
        let rest = strip_prefix(folder, &self.root)?;
        let mut at = 0u32;
        for part in rest.components() {
            let Component::Normal(name) = part else { return None };
            let name = name.to_str()?;
            at = *self.nodes[at as usize].children.iter().find(|&&c| {
                let n = &self.nodes[c as usize];
                n.kind == Kind::Folder && same_name(&n.name, name)
            })?;
        }
        Some(at)
    }

    /// Adds `node` below `parent` and returns its index.
    pub fn push(&mut self, node: Node) -> u32 {
        let index = u32::try_from(self.nodes.len()).unwrap_or(u32::MAX);
        let parent = node.parent;
        self.nodes.push(node);
        self.nodes[parent as usize].children.push(index);
        index
    }

    /// Adds the size and file count of leaf `i` to all its ancestors.
    pub fn add_up(&mut self, i: u32) {
        let (size, files) = (self.nodes[i as usize].size, self.nodes[i as usize].files);
        let mut p = self.nodes[i as usize].parent;
        loop {
            let node = &mut self.nodes[p as usize];
            node.size += size;
            node.files += files;
            if p == 0 {
                break;
            }
            p = node.parent;
        }
    }

    /// Sorts every node's children, largest first, and counts the folders.
    pub fn sort(&mut self) {
        self.folders = self.nodes.iter().skip(1).filter(|n| n.kind == Kind::Folder).count() as u64;
        for i in 0..self.nodes.len() {
            let mut children = std::mem::take(&mut self.nodes[i].children);
            children.sort_unstable_by(|&a, &b| self.nodes[b as usize].size.cmp(&self.nodes[a as usize].size));
            self.nodes[i].children = children;
        }
    }
}

/// `path` below `base` (or empty for `base` itself); paths compare without case on Windows.
pub fn strip_prefix<'a>(path: &'a Path, base: &Path) -> Option<&'a Path> {
    if let Ok(rest) = path.strip_prefix(base) {
        return Some(rest);
    }
    if !cfg!(windows) {
        return None;
    }
    let (mut p, b) = (path.components(), base.components());
    for want in b {
        let have = p.next()?;
        if !same_name(have.as_os_str().to_str()?, want.as_os_str().to_str()?) {
            return None;
        }
    }
    Some(p.as_path())
}

fn same_name(a: &str, b: &str) -> bool {
    a == b || (cfg!(windows) && a.to_lowercase() == b.to_lowercase())
}

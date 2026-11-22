//! The FSN view's scan database, as in the original: every whole-tree scan is saved, so a tree visited again
//! appears at once from its last scan while a new one runs. One binary file per scanned folder and scan limits in
//! the local data folder (a cache: not roamed), named by a hash of both; the newest [`KEEP`] files stay. A file of
//! another format version, of other limits or that does not hold together is ignored (the scan replaces it). A
//! tree with names that are not valid Unicode is not saved, since such names have no portable byte form. Tags and
//! cut marks are not part of it: they come from the tag index and the clipboard. [`changes`] tells what a new scan
//! added and removed, so the view grows and sinks just that.

use super::class::FileClass;
use super::scan::{Limits, NONE, Node, NodeKind, Tree};
use std::collections::HashMap;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const MAGIC: &[u8; 8] = b"FMFSNDB\0";
const VERSION: u32 = 1;
/// Saved trees kept; the least recently scanned go.
const KEEP: usize = 32;
const EXTENSION: &str = "fsn";
/// Bytes of one node: name start, name length, lowercase length, parent, kind, size, own, modified, complete,
/// first, files, folders, entries, flags.
const NODE_BYTES: usize = 4 * 4 + 1 + 3 * 8 + 1 + 4 * 4 + 1;

/// Node kinds as stored (a file's class follows from its name).
const KIND_UNREAD: u8 = 0;
const KIND_READ: u8 = 1;
const KIND_FILE: u8 = 2;

/// The folder of the saved trees.
pub fn dir() -> PathBuf {
    crate::store::local_data_dir().join("fsn")
}

/// The tree last saved for `root` scanned with `limits`, if there is one that holds together.
pub fn load(dir: &Path, root: &Path, limits: &Limits) -> Option<Tree> {
    let bytes = std::fs::read(file(dir, root, limits)).ok()?;
    decode(&bytes, root, limits)
}

/// Saves `tree` (scanned below `root` with `limits`); an unchanged file is only marked as used now. Then the
/// oldest files beyond [`KEEP`] go.
pub fn save(dir: &Path, root: &Path, limits: &Limits, tree: &Tree) -> io::Result<()> {
    let path = file(dir, root, limits);
    if !tree.raw_names.is_empty() {
        // An older save would show names that are gone.
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let bytes = encode(tree, root, limits);
    if std::fs::read(&path).is_ok_and(|old| old == bytes) {
        filetime::set_file_mtime(&path, filetime::FileTime::now())?;
    } else {
        crate::store::write_atomic(&path, &bytes)?;
    }
    drop_oldest(dir);
    Ok(())
}

/// What a new scan of the same folder added and removed against an older one.
#[derive(Clone, Debug, Default)]
pub struct Changes {
    /// Nodes of the new tree that the old one does not have (only the top of a new subtree), ascending.
    pub came: Vec<u32>,
    /// Nodes of the old tree that the new one does not have (only the top of a removed subtree), ascending.
    pub gone: Vec<u32>,
}

/// Compares `old` and `new` folder by folder, matching children by name.
pub fn changes(old: &Tree, new: &Tree) -> Changes {
    let mut out = Changes::default();
    let mut by_name: HashMap<&str, u32> = HashMap::new();
    let mut pairs: Vec<(Range<u32>, Range<u32>)> = vec![(0..old.tops, 0..new.tops)];
    while let Some((was, is)) = pairs.pop() {
        by_name.clear();
        by_name.extend(was.map(|o| (old.name(o), o)));
        for n in is {
            let Some(o) = by_name.remove(new.name(n)) else {
                out.came.push(n);
                continue;
            };
            match (old.nodes[o as usize].is_folder(), new.nodes[n as usize].is_folder()) {
                (true, true) => pairs.push((old.children(o), new.children(n))),
                (false, false) => {}
                _ => {
                    out.gone.push(o);
                    out.came.push(n);
                }
            }
        }
        out.gone.extend(by_name.values().copied());
    }
    out.came.sort_unstable();
    out.gone.sort_unstable();
    out
}

/// The file of `root` scanned with `limits`.
fn file(dir: &Path, root: &Path, limits: &Limits) -> PathBuf {
    let mut hasher = blake3::Hasher::new();
    hasher.update(root.as_os_str().as_encoded_bytes());
    hasher.update(&limit_bytes(limits));
    let hex = hasher.finalize().to_hex();
    dir.join(format!("{}.{EXTENSION}", &hex[..32]))
}

fn limit_bytes(l: &Limits) -> [u8; 15] {
    let mut b = [0u8; 15];
    b[0] = l.levels;
    b[1..5].copy_from_slice(&l.files_per_dir.to_le_bytes());
    b[5..9].copy_from_slice(&l.dirs_per_dir.to_le_bytes());
    b[9..13].copy_from_slice(&l.max_nodes.to_le_bytes());
    (b[13], b[14]) = (l.show_hidden as u8, l.mounted_tops as u8);
    b
}

/// Deletes the least recently used files beyond [`KEEP`].
fn drop_oldest(dir: &Path) {
    let Ok(read) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<(SystemTime, PathBuf)> = read
        .filter_map(|e| {
            let e = e.ok()?;
            let path = e.path();
            let saved = path.extension().is_some_and(|x| x == EXTENSION);
            saved.then_some(())?;
            Some((e.metadata().ok()?.modified().ok()?, path))
        })
        .collect();
    if files.len() <= KEEP {
        return;
    }
    files.sort_unstable_by_key(|f| std::cmp::Reverse(f.0));
    for (_, path) in &files[KEEP..] {
        let _ = std::fs::remove_file(path);
    }
}

fn encode(tree: &Tree, root: &Path, limits: &Limits) -> Vec<u8> {
    let root = root.as_os_str().as_encoded_bytes();
    let mut out = Vec::with_capacity(64 + root.len() + tree.names.len() + tree.nodes.len() * NODE_BYTES);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.extend_from_slice(&limit_bytes(limits));
    out.extend_from_slice(&(root.len() as u32).to_le_bytes());
    out.extend_from_slice(root);
    for n in [tree.tops, tree.nodes.len() as u32, tree.names.len() as u32] {
        out.extend_from_slice(&n.to_le_bytes());
    }
    out.extend_from_slice(tree.names.as_bytes());
    for n in &tree.nodes {
        for v in [n.name_start, n.name_len, n.lower_len, n.parent] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.push(match n.kind {
            NodeKind::Folder { read: false } => KIND_UNREAD,
            NodeKind::Folder { read: true } => KIND_READ,
            NodeKind::File(_) => KIND_FILE,
        });
        out.extend_from_slice(&n.size.to_le_bytes());
        out.extend_from_slice(&n.own.to_le_bytes());
        out.extend_from_slice(&n.modified.to_le_bytes());
        out.push(n.complete as u8);
        for v in [n.first, n.files, n.dirs, n.entries] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.push(n.flags);
    }
    out
}

/// Reads bytes off the front of a saved file.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.0.len() < n {
            return None;
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Some(head)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }

    fn u64(&mut self) -> Option<u64> {
        self.array().map(u64::from_le_bytes)
    }
}

/// The tree in `bytes` when it was saved for `root` and `limits` and holds together (every name, parent and child
/// range in bounds), so nothing that reads it can fail.
fn decode(bytes: &[u8], root: &Path, limits: &Limits) -> Option<Tree> {
    let mut r = Reader(bytes);
    let head_fits = r.take(MAGIC.len())? == MAGIC && r.u32()? == VERSION && r.array()? == limit_bytes(limits);
    let root_len = r.u32()? as usize;
    if !head_fits || r.take(root_len)? != root.as_os_str().as_encoded_bytes() {
        return None;
    }
    let (tops, count, names_len) = (r.u32()?, r.u32()?, r.u32()? as usize);
    if tops > count || r.0.len() != names_len + count as usize * NODE_BYTES {
        return None;
    }
    let names = String::from_utf8(r.take(names_len)?.to_vec()).ok()?;
    let mut nodes: Vec<Node> = Vec::with_capacity(count as usize);
    for i in 0..count {
        let (name_start, name_len, lower_len, parent) = (r.u32()?, r.u32()?, r.u32()?, r.u32()?);
        let kind = r.u8()?;
        let (size, own, modified) = (r.u64()?, r.u64()?, r.u64()? as i64);
        let complete = r.u8()? != 0;
        let (first, files, dirs, entries) = (r.u32()?, r.u32()?, r.u32()?, r.u32()?);
        let flags = r.u8()?;
        let name_end = name_start as u64 + name_len as u64;
        let bounds = [name_start as u64, name_end, name_end + lower_len as u64];
        if bounds.iter().any(|&b| b > names_len as u64 || !names.is_char_boundary(b as usize)) {
            return None;
        }
        let parent_fits = match i < tops {
            true => parent == NONE,
            false => parent < i && nodes[parent as usize].is_folder(),
        };
        let children = files as u64 + dirs as u64;
        let children_fit = children == 0 || (kind == KIND_READ && first > i && first as u64 + children <= count as u64);
        if !parent_fits || !children_fit {
            return None;
        }
        let name = &names[name_start as usize..(name_start + name_len) as usize];
        let kind = match kind {
            KIND_UNREAD => NodeKind::Folder { read: false },
            KIND_READ => NodeKind::Folder { read: true },
            KIND_FILE => NodeKind::File(FileClass::of_name(name)),
            _ => return None,
        };
        nodes.push(Node {
            name_start,
            name_len,
            lower_len,
            parent,
            kind,
            size,
            own,
            modified,
            complete,
            first,
            files,
            dirs,
            entries,
            flags,
        });
    }
    let tree = Tree { nodes, tops, names, raw_names: Vec::new() };
    // Every child names its folder as parent.
    let consistent = (0..count).all(|i| tree.children(i).all(|c| tree.nodes[c as usize].parent == i));
    consistent.then_some(tree)
}

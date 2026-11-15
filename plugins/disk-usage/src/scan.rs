//! Scanning a folder into a [`Tree`]: several threads read folders, one thread (the caller's) builds the tree from
//! what they found and hands them the subfolders. Only the largest files of a folder get a name (an allocation);
//! unreadable folders count as empty. A file with several names counts once.

use crate::os;
use crate::tree::{FILES_PER_FOLDER, Kind, Node, Tree};
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, mpsc};
use std::time::Duration;

/// Time between two calls of the progress callback.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(200);
/// Threads that read folders at most.
const THREADS_MAX: usize = 8;

/// Running totals while scanning.
#[derive(Debug, Default)]
pub struct Progress {
    pub bytes: AtomicU64,
    pub files: AtomicU64,
    pub folders: AtomicU64,
}

/// One folder as a reading thread found it.
struct Listing {
    node: u32,
    dir: PathBuf,
    /// The largest files.
    files: Vec<(Box<str>, u64)>,
    /// The other files: bytes and count.
    rest: (u64, u64),
    folders: Vec<Box<str>>,
}

/// The folders waiting to be read; `done` ends the reading threads.
#[derive(Default)]
struct Queue {
    work: Mutex<(VecDeque<(u32, PathBuf)>, bool)>,
    ready: Condvar,
}

impl Queue {
    fn next(&self) -> Option<(u32, PathBuf)> {
        let mut guard = self.work.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        loop {
            if let Some(work) = guard.0.pop_front() {
                return Some(work);
            }
            if guard.1 {
                return None;
            }
            guard = self.ready.wait(guard).unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }

    fn add(&self, work: impl IntoIterator<Item = (u32, PathBuf)>, done: bool) {
        let mut guard = self.work.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.0.extend(work);
        guard.1 |= done;
        drop(guard);
        self.ready.notify_all();
    }
}

/// What every reading thread shares.
struct Reading<'a> {
    queue: Queue,
    device: Option<u64>,
    /// Files with several names seen so far: a later name adds no bytes.
    linked: Mutex<HashSet<(u64, u64)>>,
    cancel: &'a AtomicBool,
    progress: &'a Progress,
}

/// Scans `root`; `None` when `cancel` was set. `tick` is called about five times a second while it runs.
pub fn scan(root: &Path, cancel: &AtomicBool, progress: &Progress, tick: &mut dyn FnMut()) -> Option<Tree> {
    let device = std::fs::metadata(root).ok().and_then(|m| os::device(&m));
    let reading = Reading { queue: Queue::default(), device, linked: Mutex::default(), cancel, progress };
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, THREADS_MAX);
    let mut tree = Tree::new(root.to_path_buf());
    let (tx, rx) = mpsc::channel::<Listing>();
    std::thread::scope(|s| {
        for _ in 0..threads {
            let (tx, reading) = (tx.clone(), &reading);
            s.spawn(move || {
                while let Some((node, dir)) = reading.queue.next() {
                    if tx.send(read(reading, node, dir)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);
        reading.queue.add([(0, root.to_path_buf())], false);
        let mut waiting = 1usize;
        while waiting > 0 {
            let listing = match rx.recv_timeout(PROGRESS_INTERVAL) {
                Ok(listing) => listing,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    tick();
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            };
            waiting -= 1;
            let work = add(&mut tree, listing);
            waiting += work.len();
            reading.queue.add(work, false);
        }
        reading.queue.add([], true);
    });
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    tree.sort();
    Some(tree)
}

/// Adds a folder's listing below its node; returns its subfolders to read.
fn add(tree: &mut Tree, listing: Listing) -> Vec<(u32, PathBuf)> {
    let Listing { node: parent, dir, files, rest, folders } = listing;
    for (name, size) in files {
        let child = tree.push(Node { name, kind: Kind::File, size, files: 1, parent, children: Vec::new() });
        tree.add_up(child);
    }
    if rest.1 > 0 {
        let node = Node {
            name: "".into(),
            kind: Kind::SmallerFiles,
            size: rest.0,
            files: rest.1,
            parent,
            children: Vec::new(),
        };
        let child = tree.push(node);
        tree.add_up(child);
    }
    folders
        .into_iter()
        .map(|name| {
            let path = dir.join(&*name);
            let node = Node { name, kind: Kind::Folder, size: 0, files: 0, parent, children: Vec::new() };
            (tree.push(node), path)
        })
        .collect()
}

/// Reads one folder (nothing once the scan is cancelled).
fn read(r: &Reading<'_>, node: u32, dir: PathBuf) -> Listing {
    let mut listing = Listing { node, dir, files: Vec::new(), rest: (0, 0), folders: Vec::new() };
    if r.cancel.load(Ordering::Relaxed) {
        return listing;
    }
    let Ok(entries) = std::fs::read_dir(&listing.dir) else { return listing };
    let (mut bytes, mut files, mut folders) = (0u64, 0u64, 0u64);
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            folders += 1;
            if os::enters(&entry, r.device) {
                listing.folders.push(entry.file_name().to_string_lossy().into());
            }
            continue;
        }
        if !kind.is_file() {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        let counted = os::link_id(&meta)
            .is_none_or(|id| r.linked.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(id));
        let size = if counted { meta.len() } else { 0 };
        files += 1;
        bytes += size;
        keep_largest(&mut listing, size, || entry.file_name().to_string_lossy().into());
    }
    r.progress.bytes.fetch_add(bytes, Ordering::Relaxed);
    r.progress.files.fetch_add(files, Ordering::Relaxed);
    r.progress.folders.fetch_add(folders, Ordering::Relaxed);
    listing
}

/// Keeps a file of `size` among the largest of the folder, or adds it to the rest; `name` only when it is kept.
fn keep_largest(listing: &mut Listing, size: u64, name: impl FnOnce() -> Box<str>) {
    if listing.files.len() < FILES_PER_FOLDER {
        listing.files.push((name(), size));
        return;
    }
    let (at, min) = listing.files.iter().enumerate().map(|(i, f)| (i, f.1)).min_by_key(|f| f.1).unwrap_or((0, 0));
    // The smallest of the kept files and the new one: the smaller goes to the rest.
    let dropped = if size > min { std::mem::replace(&mut listing.files[at], (name(), size)).1 } else { size };
    listing.rest.0 += dropped;
    listing.rest.1 += 1;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn scanned(dir: &Path) -> Tree {
        scan(dir, &AtomicBool::new(false), &Progress::default(), &mut || {}).expect("not cancelled")
    }

    #[test]
    fn scan_sums_up_and_keeps_the_largest_files() {
        let dir = tempfile::tempdir().expect("temp dir");
        let d = dir.path();
        fs::create_dir_all(d.join("a/b")).expect("folders");
        fs::write(d.join("a/b/big"), [0u8; 1000]).expect("file");
        for i in 0..FILES_PER_FOLDER + 3 {
            fs::write(d.join(format!("f{i}")), vec![0u8; i + 1]).expect("file");
        }
        let tree = scanned(d);
        let root = &tree.nodes[0];
        assert_eq!(root.size, 1000 + (1..=(FILES_PER_FOLDER as u64 + 3)).sum::<u64>());
        assert_eq!(root.files, FILES_PER_FOLDER as u64 + 4);
        let first = &tree.nodes[root.children[0] as usize];
        assert_eq!((&*first.name, first.size), ("a", 1000), "largest first");
        let smaller = root.children.iter().map(|&c| &tree.nodes[c as usize]).find(|n| n.kind == Kind::SmallerFiles);
        assert_eq!(smaller.map(|n| (n.size, n.files)), Some(((1..=3).sum(), 3)));
        let big = tree.nodes.iter().position(|n| &*n.name == "big").expect("big") as u32;
        assert_eq!(tree.path(big), d.join("a/b/big"));
        assert_eq!(tree.find(&d.join("a/b")).map(|i| tree.path(i)), Some(d.join("a/b")));
        assert_eq!(tree.find(&d.join("a/missing")), None);
        assert_eq!(tree.folders, 2);
    }

    #[cfg(unix)]
    #[test]
    fn links_count_once_and_are_not_followed() {
        let dir = tempfile::tempdir().expect("temp dir");
        let d = dir.path();
        fs::create_dir(d.join("real")).expect("folder");
        fs::write(d.join("real/f"), [0u8; 100]).expect("file");
        fs::hard_link(d.join("real/f"), d.join("second")).expect("hard link");
        std::os::unix::fs::symlink(d.join("real"), d.join("link")).expect("symlink");
        let tree = scanned(d);
        assert_eq!((tree.nodes[0].size, tree.nodes[0].files), (100, 2));
        assert_eq!(tree.folders, 1, "the link to a folder is not entered");
    }

    #[test]
    fn a_cancelled_scan_has_no_tree() {
        let dir = tempfile::tempdir().expect("temp dir");
        assert!(scan(dir.path(), &AtomicBool::new(true), &Progress::default(), &mut || {}).is_none());
    }
}

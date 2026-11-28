//! An in-memory folder tree behind the file system's `DirReader` port: every folder below the root is a small
//! synthetic listing made from its path (the same on every read), so the views' scans read no disk.

use crate::data::{Rng, item};
use filemar_fs::listing::{DirReader, ItemMeta};
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

/// Folders this deep below the root hold files only.
const DEPTH: usize = 5;
/// Items of a folder below the root: at least this many, plus up to `SPREAD` more.
const ITEMS: u64 = 10;
const SPREAD: u64 = 70;
/// Share of folders among them (percent), above `DEPTH`.
const FOLDERS: u64 = 15;

pub(crate) struct MemoryTree {
    root: PathBuf,
}

impl MemoryTree {
    pub(crate) fn new(root: &Path) -> MemoryTree {
        MemoryTree { root: root.to_path_buf() }
    }
}

/// FNV-1a over the path's bytes: the seed of a folder's contents.
fn seed(path: &Path) -> u64 {
    path.as_os_str()
        .as_encoded_bytes()
        .iter()
        .fold(0xCBF2_9CE4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3))
}

impl DirReader for MemoryTree {
    fn read_dir(&self, dir: &Path, visit: &mut dyn FnMut(&OsStr, ItemMeta)) -> io::Result<()> {
        let below = dir.strip_prefix(&self.root).map_err(|_| io::Error::from(io::ErrorKind::NotFound))?;
        let depth = below.components().count();
        let mut rng = Rng::new(seed(below));
        let folders = if depth < DEPTH { FOLDERS } else { 0 };
        let mut name = String::new();
        for k in 0..ITEMS + rng.below(SPREAD) {
            let meta = item(&mut rng, k, folders, &mut name);
            visit(OsStr::new(&name), meta);
        }
        Ok(())
    }
}

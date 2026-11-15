//! File helpers of the functional self-tests: test folders in the temp folder, copying and comparing trees.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::Hasher;
use std::io;
use std::path::{Path, PathBuf};

/// A fresh, empty folder `<name>` in filemar's own temporary folder (an old one is removed first). It goes away
/// when filemar exits.
pub fn fresh_root(name: &str) -> PathBuf {
    let root = filemar_platform::temp::dir().unwrap_or_else(|_| std::env::temp_dir()).join(format!("filemar-{name}"));
    remove_tree(&root);
    let _ = fs::create_dir_all(&root);
    root
}

/// Removes `dir` with everything in it, also read-only and unreadable items.
pub fn remove_tree(dir: &Path) {
    if !dir.exists() {
        return;
    }
    make_writable(dir);
    let _ = fs::remove_dir_all(dir);
}

fn make_writable(path: &Path) {
    if let Ok(meta) = fs::symlink_metadata(path) {
        let mut perms = meta.permissions();
        #[allow(clippy::permissions_set_readonly_false)] // intended: the test data is deleted next
        perms.set_readonly(false);
        let _ = fs::set_permissions(path, perms);
        if meta.is_dir()
            && let Ok(entries) = fs::read_dir(path)
        {
            for entry in entries.flatten() {
                make_writable(&entry.path());
            }
        }
    }
}

/// Every file below `dir` as "relative path = content hash", sorted; folders as "relative path/".
pub fn digest(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let rel = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        if path.is_dir() {
            out.push(format!("{rel}/"));
            walk(root, &path, out);
        } else {
            let mut hasher = DefaultHasher::new();
            hasher.write(&fs::read(&path).unwrap_or_default());
            out.push(format!("{rel}={:016x}", hasher.finish()));
        }
    }
}

/// Copies the tree `from` to `to` (created), keeping read-only flags.
pub fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// Sets or clears the read-only flag of `path`.
pub fn set_readonly(path: &Path, readonly: bool) {
    if let Ok(meta) = fs::metadata(path) {
        let mut perms = meta.permissions();
        perms.set_readonly(readonly);
        let _ = fs::set_permissions(path, perms);
    }
}

/// Small deterministic pseudo random numbers for test data.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }

    pub fn next(&mut self) -> u64 {
        // xorshift64
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    pub fn bytes(&mut self, len: usize) -> Vec<u8> {
        let mut v = Vec::with_capacity(len + 8);
        while v.len() < len {
            v.extend_from_slice(&self.next().to_le_bytes());
        }
        v.truncate(len);
        v
    }
}

/// Names of the items in `dir`, sorted.
pub fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    v.sort();
    v
}

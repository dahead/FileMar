//! The first stage: every file below the scanned folders with its size, time and (for hard links) identity. Paths
//! go into one arena instead of a string per file. Links are not followed, hidden items and skipped names are left
//! out (a file the user picked directly is always taken), a folder inside another scanned folder is walked once.
//! Pseudo file systems below a scanned folder (Linux `/proc`, `/sys`, `/dev`, …) are not entered.

use super::os::{self, FileId};
use super::{Cancelled, Options, Stage};
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Files between two progress reports.
const REPORT_EVERY: usize = 1024;

/// A file the walk found; its path is `Files::names[start..start + len]`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Entry {
    start: usize,
    len: u32,
    pub size: u64,
    /// Seconds since 1970.
    pub modified: i64,
    pub id: Option<FileId>,
}

/// The files found, their paths in one arena.
#[derive(Debug, Default)]
pub(super) struct Files {
    names: String,
    pub entries: Vec<Entry>,
    /// Folders that could not be read.
    pub unreadable: usize,
}

impl Files {
    pub fn path(&self, i: u32) -> &str {
        let e = &self.entries[i as usize];
        &self.names[e.start..e.start + e.len as usize]
    }

    pub fn entry(&self, i: u32) -> &Entry {
        &self.entries[i as usize]
    }

    pub fn set_id(&mut self, i: u32, id: Option<FileId>) {
        self.entries[i as usize].id = id;
    }

    fn push(&mut self, path: &str, meta: &Metadata) {
        let Ok(len) = u32::try_from(path.len()) else { return };
        let start = self.names.len();
        self.names.push_str(path);
        self.entries.push(Entry { start, len, size: meta.len(), modified: seconds(meta), id: os::entry_id(meta) });
    }
}

/// Modification time in seconds since 1970 (negative before); 0 when unknown.
pub fn seconds(meta: &Metadata) -> i64 {
    match meta.modified().map(|t| t.duration_since(UNIX_EPOCH)) {
        Ok(Ok(d)) => i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
        Ok(Err(e)) => -i64::try_from(e.duration().as_secs()).unwrap_or(i64::MAX),
        Err(_) => 0,
    }
}

/// The roots to walk: each once, none inside another.
fn distinct_roots(roots: &[String]) -> Vec<&Path> {
    let mut out: Vec<&Path> = Vec::with_capacity(roots.len());
    for root in roots.iter().map(Path::new) {
        if out.iter().any(|r| root.starts_with(r)) {
            continue;
        }
        out.retain(|r| !r.starts_with(root));
        out.push(root);
    }
    out
}

pub(super) fn walk(roots: &[String], o: &Options, report: &mut dyn FnMut(Stage) -> bool) -> Result<Files, Cancelled> {
    let mut files = Files::default();
    let mut dirs: Vec<PathBuf> = Vec::new();
    for root in distinct_roots(roots) {
        match std::fs::symlink_metadata(root) {
            Ok(meta) if meta.is_file() => {
                if let Some(path) = root.to_str() {
                    files.push(path, &meta);
                }
            }
            Ok(meta) if meta.is_dir() => dirs.push(root.to_path_buf()),
            _ => files.unreadable += 1,
        }
    }
    let pseudo = os::pseudo_mounts();
    let mut buf: Vec<char> = Vec::new();
    let mut next_report = REPORT_EVERY;
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            files.unreadable += 1;
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if (!o.hidden && os::hidden(name, &entry)) || o.skip.matches(name, &mut buf) {
                continue;
            }
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                let path = entry.path();
                if pseudo.binary_search(&path).is_err() {
                    dirs.push(path);
                }
            } else if kind.is_file()
                && let Ok(meta) = entry.metadata()
                && meta.len() >= o.min_size.max(1)
                && let Some(path) = entry.path().to_str()
            {
                files.push(path, &meta);
            }
        }
        if files.entries.len() >= next_report {
            next_report = files.entries.len() + REPORT_EVERY;
            if !report(Stage::Reading { files: files.entries.len() }) {
                return Err(Cancelled);
            }
        }
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::pattern::Patterns;

    fn names(files: &Files, base: &Path) -> Vec<String> {
        let mut out: Vec<String> = (0..files.entries.len() as u32)
            .map(|i| Path::new(files.path(i)).strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"))
            .collect();
        out.sort();
        out
    }

    #[test]
    fn walk_skips_hidden_names_small_files_and_nested_roots() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        for (path, data) in [("a.txt", "aa"), ("sub/b.txt", "bb"), ("sub/empty", ""), ("skip/c.txt", "cc")] {
            let p = base.join(path);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, data).unwrap();
        }
        #[cfg(unix)]
        {
            std::fs::create_dir(base.join(".hidden")).unwrap();
            std::fs::write(base.join(".hidden/d.txt"), "dd").unwrap();
            std::os::unix::fs::symlink(base.join("a.txt"), base.join("link.txt")).unwrap();
        }
        let root = base.to_string_lossy().into_owned();
        let sub = base.join("sub").to_string_lossy().into_owned();
        let o = Options { skip: Patterns::parse("SKIP"), ..Options::default() };
        let files = walk(&[sub.clone(), root.clone(), sub], &o, &mut |_| true).unwrap();
        assert_eq!(names(&files, base), ["a.txt", "sub/b.txt"], "no empty file, link, hidden or skipped item");
        let o = Options { hidden: true, min_size: 2, ..Options::default() };
        let files = walk(std::slice::from_ref(&root), &o, &mut |_| true).unwrap();
        let expected: &[&str] = if cfg!(unix) {
            &[".hidden/d.txt", "a.txt", "skip/c.txt", "sub/b.txt"]
        } else {
            &["a.txt", "skip/c.txt", "sub/b.txt"]
        };
        assert_eq!(names(&files, base), expected);
        let o = Options { min_size: 3, ..Options::default() };
        assert!(walk(std::slice::from_ref(&root), &o, &mut |_| true).unwrap().entries.is_empty());
        let picked = base.join("sub/empty").to_string_lossy().into_owned();
        let files = walk(&[picked, base.join("gone").to_string_lossy().into_owned()], &o, &mut |_| true).unwrap();
        assert_eq!((files.entries.len(), files.unreadable), (1, 1), "a picked file is taken whatever its size");
    }
}

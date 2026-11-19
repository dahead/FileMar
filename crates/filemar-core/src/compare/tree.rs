//! Comparing two folders by everything below them (with [`super::CompareOptions::subfolders`]): they are the same
//! when both hold the same names, of the same kind, and every pair of files is the same under the options (time and
//! size, size alone, or bytes). The walk reads both folders level by level and ends at the first difference;
//! byte comparisons wait until the whole tree matched by names and sizes, so a cheap difference spares them.
//! Linked folders and mounted file systems below are not entered (they compare by existence), and a folder that
//! cannot be read on either side is left out.

use super::{CompareMode, CompareOptions};
use crate::control::{Cancelled, Control};
use crate::dir_reader::{DirReader, Volumes};
use crate::listing::Listing;
use crate::paths::PathCase;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// What a byte comparison result was read at: the size, and the modification and change times of both files (the
/// change time also moves when a tool writes a file and puts its old modification time back).
pub type FileStamp = (u64, [i64; 4]);

/// Two files of equal size below the compared folders whose bytes decide (content mode).
pub struct BytePair<'a> {
    pub a: &'a Path,
    pub b: &'a Path,
    /// Where they lie below the compared folders: the matched names joined with `/` (a cache key).
    pub key: &'a str,
    pub stamp: FileStamp,
}

/// Compares folder pairs below two roots (the two lists' folders).
pub struct TreeCompare<'a> {
    reader: &'a dyn DirReader,
    volumes: (Volumes, Volumes),
    case: PathCase,
    options: CompareOptions,
}

/// A pair of folders still to read: both paths and the key of the pair.
type Level = (PathBuf, PathBuf, String);

impl<'a> TreeCompare<'a> {
    /// Learns which file systems are mounted below `roots` (once per comparison).
    pub fn new(reader: &'a dyn DirReader, roots: (&Path, &Path), case: PathCase, options: CompareOptions) -> Self {
        Self { reader, volumes: (reader.volumes(roots.0), reader.volumes(roots.1)), case, options }
    }

    /// Whether the folders `a` and `b` (their entries' attributes `attrs`) are entered: neither is a link (unless
    /// the platform enters it, a cloud folder) or another file system.
    pub fn enters(&self, a: &Path, b: &Path, attrs: (u32, u32)) -> bool {
        self.volumes.0.enters(self.reader, a, attrs.0) && self.volumes.1.enters(self.reader, b, attrs.1)
    }

    /// Whether everything below `a` and `b` is the same. `key` names the pair (passed on, extended, to `bytes`);
    /// `bytes` compares the contents of two files of equal size (`None`: unreadable, their times decide).
    pub fn same(
        &self,
        a: &Path,
        b: &Path,
        key: &str,
        control: &Control,
        bytes: &mut dyn FnMut(&BytePair) -> Option<bool>,
    ) -> Result<bool, Cancelled> {
        let mut levels: Vec<Level> = vec![(a.to_path_buf(), b.to_path_buf(), key.to_owned())];
        let mut by_bytes: Vec<FileStampedPair> = Vec::new();
        while let Some(level) = levels.pop() {
            control.checkpoint()?;
            if !self.same_level(level, &mut levels, &mut by_bytes) {
                return Ok(false);
            }
        }
        for (a, b, key, stamp) in &by_bytes {
            control.checkpoint()?;
            let same = match bytes(&BytePair { a, b, key, stamp: *stamp }) {
                Some(same) => same,
                None => self.options.time_order(stamp.1[0], stamp.1[2]) == Ordering::Equal,
            };
            if !same {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Compares the entries of one pair of folders: subfolders to enter go to `levels`, files whose bytes decide to
    /// `by_bytes`. False at the first difference.
    fn same_level(&self, (a, b, key): Level, levels: &mut Vec<Level>, by_bytes: &mut Vec<FileStampedPair>) -> bool {
        let (Some(la), Some(lb)) = (read(self.reader, &a), read(self.reader, &b)) else { return true };
        if la.len() != lb.len() {
            return false;
        }
        let case = self.case;
        let by_name: HashMap<&str, usize> = (0..lb.len()).map(|j| (super::key(&lb, j, case), j)).collect();
        // Two names that match one (only where names differing in case can share a folder) are no pair.
        let mut matched = vec![false; lb.len()];
        for i in 0..la.len() {
            let name = super::key(&la, i, case);
            let Some(&j) = by_name.get(name) else { return false };
            if std::mem::replace(&mut matched[j], true) {
                return false;
            }
            let (x, y) = (la.item(i), lb.item(j));
            if x.is_dir() != y.is_dir() {
                return false;
            }
            if x.is_dir() {
                let (pa, pb) = (a.join(la.os_name(i)), b.join(lb.os_name(j)));
                if self.enters(&pa, &pb, (x.attrs, y.attrs)) {
                    levels.push((pa, pb, format!("{key}/{name}")));
                }
                continue;
            }
            if x.size != y.size {
                return false;
            }
            match self.options.mode {
                CompareMode::Size => {}
                CompareMode::Fast => {
                    if self.options.time_order(x.modified, y.modified) != Ordering::Equal {
                        return false;
                    }
                }
                CompareMode::Content => {
                    let stamp = (x.size, [x.modified, la.changed(i), y.modified, lb.changed(j)]);
                    by_bytes.push((a.join(la.os_name(i)), b.join(lb.os_name(j)), format!("{key}/{name}"), stamp));
                }
            }
        }
        true
    }
}

/// Two files whose bytes decide, with their key and stamp (see [`BytePair`]).
type FileStampedPair = (PathBuf, PathBuf, String, FileStamp);

/// Every entry of `dir`, hidden ones included; `None` when it cannot be read.
fn read(reader: &dyn DirReader, dir: &Path) -> Option<Listing> {
    let mut listing = Listing::with_capacity(32);
    reader.read_dir(dir, &mut |name, meta| listing.push_os(name, meta)).ok()?;
    Some(listing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dir_reader::StdDirReader;
    use std::fs;

    fn tree(root: &Path, files: &[(&str, &str)]) {
        for (path, text) in files {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }

    fn same(a: &Path, b: &Path, mode: CompareMode) -> bool {
        let options = CompareOptions { mode, subfolders: true, ..Default::default() };
        let walk = TreeCompare::new(&StdDirReader, (a, b), PathCase::Sensitive, options);
        let mut read = |p: &BytePair| crate::file_ops::same_content(p.a, p.b, &Control::new()).ok();
        walk.same(a, b, "x", &Control::new(), &mut read).unwrap()
    }

    #[test]
    fn equal_trees_are_the_same() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let files = [("f.txt", "one"), ("sub/deep/g.txt", "two"), ("sub/h", "")];
        tree(a.path(), &files);
        tree(b.path(), &files);
        assert!(same(a.path(), b.path(), CompareMode::Size));
        assert!(same(a.path(), b.path(), CompareMode::Content));
    }

    #[test]
    fn a_file_missing_deep_down_differs() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        tree(a.path(), &[("sub/deep/g.txt", "two"), ("sub/deep/extra", "")]);
        tree(b.path(), &[("sub/deep/g.txt", "two")]);
        assert!(!same(a.path(), b.path(), CompareMode::Size));
    }

    #[test]
    fn content_mode_reads_files_of_equal_size() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        tree(a.path(), &[("sub/g.txt", "abc")]);
        tree(b.path(), &[("sub/g.txt", "abd")]);
        assert!(same(a.path(), b.path(), CompareMode::Size), "size alone sees no difference");
        assert!(!same(a.path(), b.path(), CompareMode::Content));
    }

    #[test]
    fn a_folder_and_a_file_of_one_name_differ() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        tree(a.path(), &[("x/y", "")]);
        tree(b.path(), &[("x", "")]);
        assert!(!same(a.path(), b.path(), CompareMode::Size));
    }

    #[test]
    fn keys_name_the_files_below_the_pair() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        tree(a.path(), &[("sub/g.txt", "abc")]);
        tree(b.path(), &[("sub/g.txt", "abc")]);
        let options = CompareOptions { mode: CompareMode::Content, subfolders: true, ..Default::default() };
        let walk = TreeCompare::new(&StdDirReader, (a.path(), b.path()), PathCase::Sensitive, options);
        let mut keys = Vec::new();
        let mut bytes = |p: &BytePair| {
            keys.push(p.key.to_owned());
            Some(true)
        };
        assert_eq!(walk.same(a.path(), b.path(), "top", &Control::new(), &mut bytes), Ok(true));
        assert_eq!(keys, ["top/sub/g.txt"]);
    }

    #[test]
    fn cancelling_stops_the_walk() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let control = Control::new();
        control.cancel();
        let walk = TreeCompare::new(&StdDirReader, (a.path(), b.path()), PathCase::Sensitive, Default::default());
        assert_eq!(walk.same(a.path(), b.path(), "x", &control, &mut |_| None), Err(Cancelled));
    }
}

//! Comparing two folders by everything below them (with [`CompareOptions::subfolders`]): they are the same
//! when both hold the same names, of the same kind, and every pair of files is the same under the options (time and
//! size, size alone, or bytes). The walk reads both folders level by level and ends at the first difference;
//! byte comparisons wait until the whole tree matched by names and sizes, so a cheap difference spares them.
//! Linked folders and mounted file systems below are not entered (they compare by existence), and a folder that
//! cannot be read on either side is left out (a "same" verdict then says [`Verdict::unread`]).

use super::listings::{self, CompareMode, CompareOptions};
use crate::control::{Cancelled, Control};
use crate::listing::{Attrs, DirReader, Volumes};
use crate::listing::{ItemIx, ItemVec, Listing};
use crate::path::{LocalPath, PathCase};
use crate::time::Timestamp;
use std::cmp::Ordering;
use std::collections::HashMap;

/// What a byte comparison result was read at: the size, and the modification and change times of both files (the
/// change time also moves when a tool writes a file and puts its old modification time back).
pub type FileStamp = (u64, [Option<Timestamp>; 4]);

/// Two files of equal size below the compared folders whose bytes decide (content mode).
pub struct BytePair<'a> {
    pub a: &'a LocalPath,
    pub b: &'a LocalPath,
    /// Where they lie below the compared folders: the matched names joined with `/` (a cache key).
    pub key: &'a str,
    pub stamp: FileStamp,
}

/// The verdict on a pair of folders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verdict {
    pub same: bool,
    /// The verdict rests on what could not be read: a pair of files whose times stood in for their bytes, or a
    /// folder left out. It must not be kept as a result.
    pub unread: bool,
}

/// Compares folder pairs below two roots (the two lists' folders).
pub struct TreeCompare<'a> {
    reader: &'a dyn DirReader,
    volumes: (Volumes, Volumes),
    case: PathCase,
    options: CompareOptions,
}

/// A pair of folders still to read: both paths and the key of the pair.
type Level = (LocalPath, LocalPath, String);

impl<'a> TreeCompare<'a> {
    /// Learns which file systems are mounted below `roots` (once per comparison).
    pub fn new(
        reader: &'a dyn DirReader,
        roots: (&LocalPath, &LocalPath),
        case: PathCase,
        options: CompareOptions,
    ) -> Self {
        Self { reader, volumes: (reader.volumes(roots.0), reader.volumes(roots.1)), case, options }
    }

    /// Whether the folders `a` and `b` (their entries' attributes `attrs`) are entered: neither is a link (unless
    /// the platform enters it, a cloud folder) or another file system.
    pub fn enters(&self, a: &LocalPath, b: &LocalPath, attrs: (Attrs, Attrs)) -> bool {
        self.volumes.0.enters(self.reader, a, attrs.0) && self.volumes.1.enters(self.reader, b, attrs.1)
    }

    /// Whether everything below `a` and `b` is the same. `key` names the pair (passed on, extended, to `bytes`);
    /// `bytes` compares the contents of two files of equal size (`None`: unreadable, their times decide, and a
    /// "same" verdict, or a "different" one from that pair, says [`Verdict::unread`]).
    pub fn same(
        &self,
        a: &LocalPath,
        b: &LocalPath,
        key: &str,
        control: &Control,
        bytes: &mut dyn FnMut(&BytePair) -> Option<bool>,
    ) -> Result<Verdict, Cancelled> {
        let mut levels: Vec<Level> = vec![(a.clone(), b.clone(), key.to_owned())];
        let mut by_bytes: Vec<FileStampedPair> = Vec::new();
        let mut unread = false;
        while let Some(level) = levels.pop() {
            control.checkpoint()?;
            if !self.same_level(level, &mut levels, &mut by_bytes, &mut unread) {
                return Ok(Verdict { same: false, unread: false });
            }
        }
        for (a, b, key, stamp) in &by_bytes {
            control.checkpoint()?;
            let same = bytes(&BytePair { a, b, key, stamp: *stamp });
            // A compare stopped while reading gives no bytes either: that is no verdict, not one by the times.
            control.checkpoint()?;
            match same {
                // A difference read from the bytes is a content result, whatever earlier pairs could not be read.
                Some(false) => return Ok(Verdict { same: false, unread: false }),
                Some(true) => {}
                None if self.options.time_order(stamp.1[0], stamp.1[2]) == Ordering::Equal => unread = true,
                None => return Ok(Verdict { same: false, unread: true }),
            }
        }
        Ok(Verdict { same: true, unread })
    }

    /// Compares the entries of one pair of folders: subfolders to enter go to `levels`, files whose bytes decide to
    /// `by_bytes`. False at the first difference; a pair that cannot be read is left out and sets `unread`.
    fn same_level(
        &self,
        (a, b, key): Level,
        levels: &mut Vec<Level>,
        by_bytes: &mut Vec<FileStampedPair>,
        unread: &mut bool,
    ) -> bool {
        let (Some(la), Some(lb)) = (read(self.reader, &a), read(self.reader, &b)) else {
            *unread = true;
            return true;
        };
        if la.len() != lb.len() {
            return false;
        }
        let case = self.case;
        let by_name: HashMap<&str, ItemIx> = lb.ixs().map(|j| (listings::key(&lb, j, case), j)).collect();
        // Two names that match one (only where names differing in case can share a folder) are no pair.
        let mut matched = ItemVec::filled(lb.len(), false);
        for i in la.ixs() {
            let name = listings::key(&la, i, case);
            let Some(&j) = by_name.get(name) else { return false };
            if std::mem::replace(&mut matched[j], true) {
                return false;
            }
            let (x, y) = (&la[i], &lb[j]);
            if x.is_dir() != y.is_dir() {
                return false;
            }
            if x.is_dir() {
                let (pa, pb) = (a.join(la.os_name(i)), b.join(lb.os_name(j)));
                if self.enters(&pa, &pb, (x.attrs(), y.attrs())) {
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
type FileStampedPair = (LocalPath, LocalPath, String, FileStamp);

/// Every entry of `dir`, hidden ones included; `None` when it cannot be read.
fn read(reader: &dyn DirReader, dir: &LocalPath) -> Option<Listing> {
    let mut listing = Listing::with_capacity(32);
    reader
        .read_dir(dir, &mut |name, meta| {
            listing.push_os(name, meta);
        })
        .ok()?;
    Some(listing)
}

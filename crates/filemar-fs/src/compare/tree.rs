//! Comparing two folders by everything below them (with [`CompareOptions::subfolders`]): they are the same
//! when both hold the same names, of the same kind, and every pair of files is the same under the options (time and
//! size, size alone, or bytes). The walk reads both folders level by level and ends at the first difference;
//! byte comparisons wait until the whole tree matched by names and sizes, so a cheap difference spares them.
//! Linked folders and mounted file systems below are not entered (they compare by existence), and a folder that
//! cannot be read on either side is left out (the verdict is then [`FolderVerdict::Unread`]).

use super::bytes::ByteVerdict;
use super::listings::{self, CompareMode, CompareOptions, Verdict};
use super::sides::Sides;
use crate::control::{Cancelled, Control};
use crate::listing::{Attrs, DirReader, Volumes};
use crate::listing::{ItemIx, ItemVec, Listing};
use crate::path::{LocalPath, PathCase};
use crate::time::Timestamp;
use std::cmp::Ordering;
use std::collections::HashMap;

/// The times of one listed item a result read from it depends on: its modification time, and its change time (which
/// also moves when a tool writes a file and puts its old modification time back).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Times {
    pub modified: Option<Timestamp>,
    pub changed: Option<Timestamp>,
}

impl Times {
    /// The times of item `i` of `listing`.
    pub fn of(listing: &Listing, i: ItemIx) -> Times {
        Times { modified: listing.item(i).modified, changed: listing.changed(i) }
    }
}

/// What a byte comparison of two files was read at: their size and the times of both.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PairStamp {
    pub size: u64,
    pub times: Sides<Times>,
}

impl PairStamp {
    /// The stamp of the pair `pair` of two listings (the size of `a`'s item: the pair is one of equal sizes).
    pub fn of(listings: Sides<&Listing>, pair: Sides<ItemIx>) -> PairStamp {
        PairStamp { size: listings.a.item(pair.a).size, times: listings.zip(pair).map(|(l, i)| Times::of(l, i)) }
    }
}

/// Where a pair lies below the compared folders: its matched names joined with `/` (in the form names are matched
/// in, lower case where the platform's paths ignore case). The key of kept results.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RelPath(String);

impl RelPath {
    /// The key of a pair right in the compared folders.
    pub fn top(name: impl Into<String>) -> RelPath {
        RelPath(name.into())
    }

    /// The key of the pair named `name` inside this one.
    pub fn child(&self, name: &str) -> RelPath {
        RelPath(format!("{}/{name}", self.0))
    }
}

/// Two files of equal size whose bytes decide (content mode).
#[derive(Clone, Debug)]
pub struct BytePair {
    pub paths: Sides<LocalPath>,
    pub key: RelPath,
    pub stamp: PairStamp,
}

/// The verdict on a pair of folders, and whether it may be kept as a result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderVerdict {
    /// Everything that decided was read.
    Read(Verdict),
    /// The verdict rests on what could not be read: a pair of files whose times stood in for their bytes, or a
    /// folder left out. It must not be kept.
    Unread(Verdict),
}

impl FolderVerdict {
    pub fn verdict(self) -> Verdict {
        match self {
            FolderVerdict::Read(v) | FolderVerdict::Unread(v) => v,
        }
    }
}

/// Compares folder pairs below two roots (the two lists' folders).
pub struct TreeCompare<'a> {
    reader: &'a dyn DirReader,
    volumes: Sides<Volumes>,
    case: PathCase,
    options: CompareOptions,
}

/// A pair of folders still to read.
struct Level {
    paths: Sides<LocalPath>,
    key: RelPath,
}

impl<'a> TreeCompare<'a> {
    /// Learns which file systems are mounted below `roots` (once per comparison).
    pub fn new(reader: &'a dyn DirReader, roots: Sides<&LocalPath>, case: PathCase, options: CompareOptions) -> Self {
        Self { reader, volumes: roots.map(|root| reader.volumes(root)), case, options }
    }

    /// Whether the folders `paths` (their entries' attributes `attrs`) are entered: neither is a link (unless the
    /// platform enters it, a cloud folder) or another file system.
    pub fn enters(&self, paths: Sides<&LocalPath>, attrs: Sides<Attrs>) -> bool {
        let Sides { a, b } =
            self.volumes.as_ref().zip(paths).zip(attrs).map(|((v, p), at)| v.enters(self.reader, p, at));
        a && b
    }

    /// Whether everything below the folders `paths` is the same. `key` names the pair (passed on, extended, to
    /// `bytes`); `bytes` compares the contents of two files of equal size (unreadable: their times decide, and the
    /// verdict is [`FolderVerdict::Unread`]; stopped: no verdict).
    pub fn same(
        &self,
        paths: Sides<LocalPath>,
        key: RelPath,
        control: &Control,
        bytes: &mut dyn FnMut(&BytePair) -> ByteVerdict,
    ) -> Result<FolderVerdict, Cancelled> {
        let mut levels = vec![Level { paths, key }];
        let mut by_bytes: Vec<BytePair> = Vec::new();
        let mut unread = false;
        while let Some(level) = levels.pop() {
            control.checkpoint()?;
            if !self.same_level(level, &mut levels, &mut by_bytes, &mut unread) {
                return Ok(FolderVerdict::Read(Verdict::Differs));
            }
        }
        for pair in &by_bytes {
            control.checkpoint()?;
            match bytes(pair) {
                // A difference read from the bytes is a content result, whatever earlier pairs could not be read.
                ByteVerdict::Differs => return Ok(FolderVerdict::Read(Verdict::Differs)),
                ByteVerdict::Same => {}
                // A compare stopped while reading gives no bytes either: that is no verdict, not one by the times.
                ByteVerdict::Stopped => return Err(Cancelled),
                ByteVerdict::Unreadable(_) => {
                    let times = pair.stamp.times;
                    if self.options.time_order(times.a.modified, times.b.modified) != Ordering::Equal {
                        return Ok(FolderVerdict::Unread(Verdict::Differs));
                    }
                    unread = true;
                }
            }
        }
        Ok(if unread { FolderVerdict::Unread(Verdict::Same) } else { FolderVerdict::Read(Verdict::Same) })
    }

    /// Compares the entries of one pair of folders: subfolders to enter go to `levels`, files whose bytes decide to
    /// `by_bytes`. False at the first difference; a pair that cannot be read is left out and sets `unread`.
    fn same_level(
        &self,
        Level { paths, key }: Level,
        levels: &mut Vec<Level>,
        by_bytes: &mut Vec<BytePair>,
        unread: &mut bool,
    ) -> bool {
        let (Some(la), Some(lb)) = (read(self.reader, &paths.a), read(self.reader, &paths.b)) else {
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
        let listed = Sides::new(&la, &lb);
        for i in la.ixs() {
            let name = listings::key(&la, i, case);
            let Some(&j) = by_name.get(name) else { return false };
            if std::mem::replace(&mut matched[j], true) {
                return false;
            }
            let pair = Sides::new(i, j);
            let (x, y) = (&la[i], &lb[j]);
            if x.is_dir() != y.is_dir() {
                return false;
            }
            let joined = || paths.as_ref().zip(listed.zip(pair)).map(|(dir, (l, k))| dir.join(l.os_name(k)));
            if x.is_dir() {
                let inner = joined();
                if self.enters(inner.as_ref(), Sides::new(x.attrs(), y.attrs())) {
                    levels.push(Level { paths: inner, key: key.child(name) });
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
                    let stamp = PairStamp::of(listed, pair);
                    by_bytes.push(BytePair { paths: joined(), key: key.child(name), stamp });
                }
            }
        }
        true
    }
}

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

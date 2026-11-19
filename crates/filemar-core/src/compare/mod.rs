//! Comparing two folders (the two lists): every item is marked as only in its folder, newer, older, of another
//! size, or the same. Items are matched by name (case-insensitively where the platform's paths are). How files are
//! told apart is [`CompareOptions`]: by time and size (fast), by size alone, or by content, where pairs of equal size
//! are left to a byte comparison ([`Comparison::pending`], settled with [`Comparison::settle`]). Folders compare by
//! existence, or with [`CompareOptions::subfolders`] by everything below them ([`tree`]; the pairs wait in
//! [`Comparison::pending_folders`]).

pub mod tree;

use crate::listing::Listing;
use crate::paths::PathCase;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Modification times closer than this count as equal (FAT stores times in 2-second steps).
const TIME_TOLERANCE: i64 = 2;
/// The daylight saving offset that FAT / exFAT times (local time) show against NTFS and Linux times (UTC).
const ONE_HOUR: i64 = 3600;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CompareMark {
    #[default]
    Same,
    /// No item of that name in the other folder.
    OnlyHere,
    /// Modified later than the other folder's item.
    Newer,
    Older,
    /// Same time, different size (or content).
    Different,
}

impl CompareMark {
    /// Place when sorting by the marks: what to copy first, the same items last.
    pub fn rank(self) -> u8 {
        match self {
            CompareMark::OnlyHere => 0,
            CompareMark::Newer => 1,
            CompareMark::Different => 2,
            CompareMark::Older => 3,
            CompareMark::Same => 4,
        }
    }

    /// Worth copying to the other side ("Select differences").
    pub fn differs(self) -> bool {
        matches!(self, CompareMark::OnlyHere | CompareMark::Newer | CompareMark::Different)
    }
}

/// How files of the same name are told apart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CompareMode {
    /// Time and size, from the listings alone.
    #[default]
    Fast,
    /// Files of equal size are compared byte by byte (the times only say which side is newer).
    Content,
    /// Size alone: for copies whose times were lost.
    Size,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CompareOptions {
    pub mode: CompareMode,
    /// Times exactly one hour apart count as equal (daylight saving offset between FAT / exFAT and NTFS).
    pub ignore_hour: bool,
    /// Folders of the same name compare by everything below them (else by existence): one that differs anywhere
    /// is [`CompareMark::Different`].
    pub subfolders: bool,
}

impl CompareOptions {
    /// How the time of `a` relates to the time of `b`: `Less` = older, `Equal` within the tolerance.
    fn time_order(self, a: i64, b: i64) -> std::cmp::Ordering {
        let d = a - b;
        if d.abs() <= TIME_TOLERANCE || (self.ignore_hour && (d.abs() - ONE_HOUR).abs() <= TIME_TOLERANCE) {
            std::cmp::Ordering::Equal
        } else {
            d.cmp(&0)
        }
    }
}

/// Totals of one side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CompareCounts {
    pub same: usize,
    pub only_here: usize,
    pub newer: usize,
    pub older: usize,
    pub different: usize,
}

/// Marks for every item of both listings (indexed like them; removed items stay `Same`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Comparison {
    pub a: Vec<CompareMark>,
    pub b: Vec<CompareMark>,
    /// Content mode: pairs of files of equal size (index in `a`, index in `b`) whose bytes decide; their marks say
    /// what the times say until [`Comparison::settle`] is called with the result.
    pub pending: Vec<(u32, u32)>,
    /// With [`CompareOptions::subfolders`]: pairs of folders whose contents decide ([`tree::TreeCompare`]); they are
    /// the same until [`Comparison::settle`] says otherwise.
    pub pending_folders: Vec<(u32, u32)>,
    options: CompareOptions,
}

impl Comparison {
    /// The byte comparison of the pending pair `(i, j)` is done: equal files are the same whatever their times;
    /// different ones keep their newer / older marks, or are different when their times are equal. For a pair of
    /// [`Comparison::pending_folders`]: whether everything below them is the same.
    pub fn settle(&mut self, (i, j): (u32, u32), same: bool) {
        let (i, j) = (i as usize, j as usize);
        let (here, there) = if same {
            (CompareMark::Same, CompareMark::Same)
        } else {
            match (self.a[i], self.b[j]) {
                (CompareMark::Same, _) => (CompareMark::Different, CompareMark::Different),
                marks => marks,
            }
        };
        self.a[i] = here;
        self.b[j] = there;
    }

    pub fn options(&self) -> CompareOptions {
        self.options
    }
}

/// The name of item `i` as names are matched: borrowed from the listing's string arena, no allocation per item.
fn key(l: &Listing, i: usize, case: PathCase) -> &str {
    match case {
        PathCase::Sensitive => l.name(i),
        PathCase::Insensitive => l.lower(i),
    }
}

/// Compares the items of `a` with the items of `b`.
pub fn compare(a: &Listing, b: &Listing, case: PathCase, options: CompareOptions) -> Comparison {
    use std::cmp::Ordering;
    let mut by_name: HashMap<&str, usize> = HashMap::with_capacity(b.len());
    for i in 0..b.len() {
        if !b.item(i).is_removed() {
            by_name.insert(key(b, i, case), i);
        }
    }
    let mut marks_a = vec![CompareMark::Same; a.len()];
    let mut marks_b = vec![CompareMark::OnlyHere; b.len()];
    let (mut pending, mut pending_folders) = (Vec::new(), Vec::new());
    for (i, mark) in marks_a.iter_mut().enumerate() {
        let item = a.item(i);
        if item.is_removed() {
            continue;
        }
        let Some(&j) = by_name.get(key(a, i, case)) else {
            *mark = CompareMark::OnlyHere;
            continue;
        };
        let other = b.item(j);
        let (here, there) = if item.is_dir() || other.is_dir() {
            if item.is_dir() == other.is_dir() {
                if options.subfolders {
                    pending_folders.push((i as u32, j as u32));
                }
                (CompareMark::Same, CompareMark::Same)
            } else {
                // A file and a folder of the same name: different things.
                (CompareMark::Different, CompareMark::Different)
            }
        } else if options.mode == CompareMode::Size {
            if item.size == other.size {
                (CompareMark::Same, CompareMark::Same)
            } else {
                (CompareMark::Different, CompareMark::Different)
            }
        } else {
            if options.mode == CompareMode::Content && item.size == other.size {
                pending.push((i as u32, j as u32));
            }
            match options.time_order(item.modified, other.modified) {
                Ordering::Greater => (CompareMark::Newer, CompareMark::Older),
                Ordering::Less => (CompareMark::Older, CompareMark::Newer),
                Ordering::Equal if item.size != other.size => (CompareMark::Different, CompareMark::Different),
                Ordering::Equal => (CompareMark::Same, CompareMark::Same),
            }
        };
        *mark = here;
        marks_b[j] = there;
    }
    for (j, mark) in marks_b.iter_mut().enumerate() {
        if b.item(j).is_removed() {
            *mark = CompareMark::Same;
        }
    }
    Comparison { a: marks_a, b: marks_b, pending, pending_folders, options }
}

/// Totals of `marks`, counting only the items in `shown`.
pub fn counts(marks: &[CompareMark], shown: &[u32]) -> CompareCounts {
    let mut c = CompareCounts::default();
    for &i in shown {
        match marks.get(i as usize) {
            Some(CompareMark::OnlyHere) => c.only_here += 1,
            Some(CompareMark::Newer) => c.newer += 1,
            Some(CompareMark::Older) => c.older += 1,
            Some(CompareMark::Different) => c.different += 1,
            Some(CompareMark::Same) => c.same += 1,
            None => {}
        }
    }
    c
}

#[cfg(test)]
mod tests;

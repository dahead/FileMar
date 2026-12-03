//! Comparing the listings of two folders: a mark per item on each side, by name, then by size, time or content.

use crate::listing::{ItemIx, ItemVec, Listing};
use crate::path::PathCase;
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;

/// Modification times closer than this count as equal (FAT stores times in 2-second steps).
const TIME_TOLERANCE: Duration = Duration::from_secs(2);
/// The daylight saving offset that FAT / exFAT times (local time) show against NTFS and Linux times (UTC).
const ONE_HOUR: Duration = Duration::from_secs(3600);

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
    /// How the time of `a` relates to the time of `b`: `Less` = older, `Equal` within the tolerance; an unknown
    /// time is older than every known one.
    pub(super) fn time_order(self, a: Option<Timestamp>, b: Option<Timestamp>) -> std::cmp::Ordering {
        let (Some(a), Some(b)) = (a, b) else { return a.cmp(&b) };
        let apart = a.since(b).or_else(|| b.since(a)).unwrap_or(Duration::MAX);
        if apart <= TIME_TOLERANCE || (self.ignore_hour && apart.abs_diff(ONE_HOUR) <= TIME_TOLERANCE) {
            std::cmp::Ordering::Equal
        } else {
            a.cmp(&b)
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
    a: ItemVec<CompareMark>,
    b: ItemVec<CompareMark>,
    /// Content mode: pairs of files of equal size (index in `a`, index in `b`) whose bytes decide; their marks say
    /// what the times say until [`Comparison::settle`] is called with the result.
    pending: Vec<(ItemIx, ItemIx)>,
    /// With [`CompareOptions::subfolders`]: pairs of folders whose contents decide ([`tree::TreeCompare`]); they are
    /// the same until [`Comparison::settle`] says otherwise.
    pending_folders: Vec<(ItemIx, ItemIx)>,
    options: CompareOptions,
}

/// The pairs of a comparison still to decide (index in `a`, index in `b`).
#[derive(Debug, Default)]
pub struct Pending {
    /// Files of equal size, decided by their bytes.
    pub files: Vec<(ItemIx, ItemIx)>,
    /// Folders, decided by their contents.
    pub folders: Vec<(ItemIx, ItemIx)>,
}

impl Comparison {
    /// The pairs still to decide (their marks say "same" until settled).
    pub fn take_pending(&mut self) -> Pending {
        Pending { files: std::mem::take(&mut self.pending), folders: std::mem::take(&mut self.pending_folders) }
    }

    /// The marks of the two sides.
    pub fn into_marks(self) -> (ItemVec<CompareMark>, ItemVec<CompareMark>) {
        (self.a, self.b)
    }

    /// The byte comparison of the pending pair `(i, j)` is done: equal files are the same whatever their times;
    /// different ones keep their newer / older marks, or are different when their times are equal. For a pair of
    /// [`Comparison::pending_folders`]: whether everything below them is the same.
    pub fn settle(&mut self, (i, j): (ItemIx, ItemIx), same: bool) {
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
pub(super) fn key(l: &Listing, i: ItemIx, case: PathCase) -> &str {
    match case {
        PathCase::Sensitive => l.name(i),
        PathCase::Insensitive => l.lower(i),
    }
}

/// Compares the items of `a` with the items of `b`.
pub fn compare(a: &Listing, b: &Listing, case: PathCase, options: CompareOptions) -> Comparison {
    use std::cmp::Ordering;
    let mut by_name: HashMap<&str, ItemIx> = HashMap::with_capacity(b.len());
    for i in b.ixs() {
        if !b[i].is_removed() {
            by_name.insert(key(b, i, case), i);
        }
    }
    let mut marks_a = ItemVec::filled(a.len(), CompareMark::Same);
    let mut marks_b = ItemVec::filled(b.len(), CompareMark::OnlyHere);
    let (mut pending, mut pending_folders) = (Vec::new(), Vec::new());
    for (i, mark) in a.ixs().zip(marks_a.iter_mut()) {
        let item = &a[i];
        if item.is_removed() {
            continue;
        }
        let Some(&j) = by_name.get(key(a, i, case)) else {
            *mark = CompareMark::OnlyHere;
            continue;
        };
        let other = &b[j];
        let (here, there) = if item.is_dir() || other.is_dir() {
            if item.is_dir() == other.is_dir() {
                if options.subfolders {
                    pending_folders.push((i, j));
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
                pending.push((i, j));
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
    for (j, mark) in b.ixs().zip(marks_b.iter_mut()) {
        if b[j].is_removed() {
            *mark = CompareMark::Same;
        }
    }
    Comparison { a: marks_a, b: marks_b, pending, pending_folders, options }
}

/// Totals of `marks`, counting only the items in `shown`.
pub fn counts(marks: &ItemVec<CompareMark>, shown: &[ItemIx]) -> CompareCounts {
    let mut c = CompareCounts::default();
    for &i in shown {
        match marks.get(i) {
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

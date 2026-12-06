//! Comparing the listings of two folders: a mark per item on each side, by name, then by size, time or content.

use super::Sides;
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

/// A mark the shown items can be narrowed to: every mark but [`CompareMark::Same`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FilterMark {
    OnlyHere,
    Newer,
    Older,
    Different,
}

impl FilterMark {
    /// Every filter mark, in the order they are offered.
    pub const ALL: [FilterMark; 4] =
        [FilterMark::OnlyHere, FilterMark::Newer, FilterMark::Older, FilterMark::Different];

    pub fn mark(self) -> CompareMark {
        match self {
            FilterMark::OnlyHere => CompareMark::OnlyHere,
            FilterMark::Newer => CompareMark::Newer,
            FilterMark::Older => CompareMark::Older,
            FilterMark::Different => CompareMark::Different,
        }
    }

    /// The filter mark of `mark` (`None`: the same on both sides, which no filter mark stands for).
    pub fn of(mark: CompareMark) -> Option<FilterMark> {
        match mark {
            CompareMark::Same => None,
            CompareMark::OnlyHere => Some(FilterMark::OnlyHere),
            CompareMark::Newer => Some(FilterMark::Newer),
            CompareMark::Older => Some(FilterMark::Older),
            CompareMark::Different => Some(FilterMark::Different),
        }
    }

    fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// A set of [`FilterMark`]s.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FilterMarks(u8);

impl FilterMarks {
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn contains(self, mark: FilterMark) -> bool {
        self.0 & mark.bit() != 0
    }

    /// The set with `mark` put in when it is not in it, taken out when it is.
    pub fn toggled(self, mark: FilterMark) -> FilterMarks {
        FilterMarks(self.0 ^ mark.bit())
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
    /// Whether these are the options a comparison starts with (time and size, nothing else).
    pub fn is_default(self) -> bool {
        self == CompareOptions::default()
    }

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

impl CompareCounts {
    /// How many items carry `mark`.
    pub fn of(self, mark: FilterMark) -> usize {
        match mark {
            FilterMark::OnlyHere => self.only_here,
            FilterMark::Newer => self.newer,
            FilterMark::Older => self.older,
            FilterMark::Different => self.different,
        }
    }
}

/// What a comparison of a pair decided: the same, or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Verdict {
    Same,
    Differs,
}

/// Marks for every item of both listings (indexed like them; removed items stay `Same`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Comparison {
    marks: Sides<ItemVec<CompareMark>>,
    /// The pairs whose bytes or contents decide; their marks say what the listings say until
    /// [`Comparison::settle`] is called with the verdict.
    pending: Pending,
    options: CompareOptions,
}

/// The pairs of a comparison still to decide (an item of `a` with the item of `b` of its name).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pending {
    /// Content mode: files of equal size, decided by their bytes (their marks say what the times say).
    pub files: Vec<Sides<ItemIx>>,
    /// With [`CompareOptions::subfolders`]: folders, decided by everything below them ([`super::TreeCompare`]; they
    /// are the same until settled otherwise).
    pub folders: Vec<Sides<ItemIx>>,
}

impl Pending {
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.folders.is_empty()
    }

    /// Pairs in all.
    pub fn len(&self) -> usize {
        self.files.len() + self.folders.len()
    }
}

impl Comparison {
    /// The pairs still to decide.
    pub fn take_pending(&mut self) -> Pending {
        std::mem::take(&mut self.pending)
    }

    /// The marks of the two sides.
    pub fn into_marks(self) -> Sides<ItemVec<CompareMark>> {
        self.marks
    }

    /// The pending pair `pair` is decided: equal files (or folders) are the same whatever their times; different
    /// ones keep their newer / older marks, or are different when their times are equal.
    pub fn settle(&mut self, pair: Sides<ItemIx>, verdict: Verdict) {
        let (here, there) = match verdict {
            Verdict::Same => (CompareMark::Same, CompareMark::Same),
            Verdict::Differs => match (self.marks.a[pair.a], self.marks.b[pair.b]) {
                (CompareMark::Same, _) => (CompareMark::Different, CompareMark::Different),
                marks => marks,
            },
        };
        self.marks.a[pair.a] = here;
        self.marks.b[pair.b] = there;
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
    let mut pending = Pending::default();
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
                    pending.folders.push(Sides::new(i, j));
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
                pending.files.push(Sides::new(i, j));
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
    Comparison { marks: Sides::new(marks_a, marks_b), pending, options }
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

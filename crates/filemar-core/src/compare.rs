//! Comparing two folders (the two lists): every item is marked as only in its folder, newer, older, of another
//! size, or the same. Items are matched by name (case-insensitively where the platform's paths are); folders are
//! compared by existence only. How files are told apart is [`CompareOptions`]: by time and size (fast), by size
//! alone, or by content, where pairs of equal size are left to a byte comparison ([`Comparison::pending`],
//! settled with [`Comparison::settle`]).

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
    options: CompareOptions,
}

impl Comparison {
    /// The byte comparison of the pending pair `(i, j)` is done: equal files are the same whatever their times;
    /// different ones keep their newer / older marks, or are different when their times are equal.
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

/// Compares the items of `a` with the items of `b`.
pub fn compare(a: &Listing, b: &Listing, case: PathCase, options: CompareOptions) -> Comparison {
    // Keys borrow from the listings' string arenas: no allocation per item.
    fn key(l: &Listing, i: usize, case: PathCase) -> &str {
        match case {
            PathCase::Sensitive => l.name(i),
            PathCase::Insensitive => l.lower(i),
        }
    }
    use std::cmp::Ordering;
    let mut by_name: HashMap<&str, usize> = HashMap::with_capacity(b.len());
    for i in 0..b.len() {
        if !b.item(i).is_removed() {
            by_name.insert(key(b, i, case), i);
        }
    }
    let mut marks_a = vec![CompareMark::Same; a.len()];
    let mut marks_b = vec![CompareMark::OnlyHere; b.len()];
    let mut pending = Vec::new();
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
    Comparison { a: marks_a, b: marks_b, pending, options }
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
mod tests {
    use super::*;
    use crate::listing::{ATTR_DIRECTORY, ItemMeta};

    fn listing(items: &[(&str, u64, i64, bool)]) -> Listing {
        let mut l = Listing::with_capacity(items.len());
        for &(name, size, modified, dir) in items {
            let attrs = if dir { ATTR_DIRECTORY } else { 0 };
            l.push_str(name, ItemMeta { size, modified, attrs, ..Default::default() });
        }
        l
    }

    #[test]
    fn marks_both_sides() {
        let a =
            listing(&[("same", 1, 100, false), ("new", 1, 200, false), ("only", 1, 1, false), ("size", 5, 50, false)]);
        let b = listing(&[
            ("same", 1, 101, false),
            ("new", 1, 100, false),
            ("size", 6, 50, false),
            ("theirs", 1, 1, false),
        ]);
        let Comparison { a: ma, b: mb, .. } = compare(&a, &b, PathCase::Sensitive, CompareOptions::default());
        use CompareMark::*;
        assert_eq!(ma, [Same, Newer, OnlyHere, Different]);
        assert_eq!(mb, [Same, Older, Different, OnlyHere]);
        let totals = CompareCounts { same: 1, only_here: 1, newer: 1, older: 0, different: 1 };
        assert_eq!(counts(&ma, &[0, 1, 2, 3]), totals);
    }

    #[test]
    fn names_match_case_insensitively_on_windows() {
        let a = listing(&[("Readme.TXT", 1, 1, false)]);
        let b = listing(&[("readme.txt", 1, 1, false)]);
        let opts = CompareOptions::default();
        assert_eq!(compare(&a, &b, PathCase::Insensitive, opts).a, [CompareMark::Same]);
        assert_eq!(compare(&a, &b, PathCase::Sensitive, opts).a, [CompareMark::OnlyHere]);
    }

    #[test]
    fn folders_compare_by_existence() {
        let a = listing(&[("dir", 0, 1, true), ("x", 0, 1, true)]);
        let b = listing(&[("dir", 0, 999, true), ("x", 3, 1, false)]);
        let ma = compare(&a, &b, PathCase::Sensitive, CompareOptions::default()).a;
        assert_eq!(ma, [CompareMark::Same, CompareMark::Different]);
    }

    #[test]
    fn one_hour_apart_is_equal_only_when_asked() {
        let a = listing(&[("f", 1, 10_000, false)]);
        let b = listing(&[("f", 1, 10_000 + 3601, false)]);
        let plain = CompareOptions::default();
        assert_eq!(compare(&a, &b, PathCase::Sensitive, plain).a, [CompareMark::Older]);
        let hour = CompareOptions { ignore_hour: true, ..plain };
        assert_eq!(compare(&a, &b, PathCase::Sensitive, hour).a, [CompareMark::Same]);
    }

    #[test]
    fn size_mode_ignores_times() {
        let a = listing(&[("same", 4, 1, false), ("other", 4, 1, false)]);
        let b = listing(&[("same", 4, 9_999, false), ("other", 5, 1, false)]);
        let opts = CompareOptions { mode: CompareMode::Size, ..Default::default() };
        let c = compare(&a, &b, PathCase::Sensitive, opts);
        assert_eq!(c.a, [CompareMark::Same, CompareMark::Different]);
        assert!(c.pending.is_empty());
    }

    #[test]
    fn content_mode_leaves_equal_sizes_to_the_bytes() {
        let a =
            listing(&[("copy", 4, 1, false), ("edit", 4, 500, false), ("tweak", 4, 7, false), ("big", 4, 1, false)]);
        let b =
            listing(&[("copy", 4, 900, false), ("edit", 4, 1, false), ("tweak", 4, 7, false), ("big", 6, 1, false)]);
        let opts = CompareOptions { mode: CompareMode::Content, ..Default::default() };
        let mut c = compare(&a, &b, PathCase::Sensitive, opts);
        assert_eq!(c.pending, [(0, 0), (1, 1), (2, 2)], "only pairs of equal size wait for their bytes");
        c.settle((0, 0), true);
        c.settle((1, 1), false);
        c.settle((2, 2), false);
        use CompareMark::*;
        assert_eq!(c.a, [Same, Newer, Different, Different]);
        assert_eq!(c.b, [Same, Older, Different, Different]);
    }
}

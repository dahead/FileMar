//! Comparing two folders (the two lists): every item is marked as only in its folder, newer, older, of another
//! size, or the same. Items are matched by name (case-insensitively where the platform's paths are); folders are
//! compared by existence only.

use crate::listing::Listing;
use crate::paths::PathCase;
use std::collections::HashMap;

/// Modification times closer than this count as equal (FAT stores times in 2-second steps).
const TIME_TOLERANCE: i64 = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CompareMark {
    #[default]
    Same,
    /// No item of that name in the other folder.
    OnlyHere,
    /// Modified later than the other folder's item.
    Newer,
    Older,
    /// Same time, different size.
    Different,
}

impl CompareMark {
    /// Worth copying to the other side ("Select differences").
    pub fn differs(self) -> bool {
        matches!(self, CompareMark::OnlyHere | CompareMark::Newer | CompareMark::Different)
    }
}

/// Totals of one side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CompareCounts {
    pub only_here: usize,
    pub newer: usize,
    pub older: usize,
    pub different: usize,
}

/// Marks for every item of `a` and of `b` (indexed like the listings; removed items stay `Same`).
pub fn compare(a: &Listing, b: &Listing, case: PathCase) -> (Vec<CompareMark>, Vec<CompareMark>) {
    // Keys borrow from the listings' string arenas: no allocation per item.
    fn key(l: &Listing, i: usize, case: PathCase) -> &str {
        match case {
            PathCase::Sensitive => l.name(i),
            PathCase::Insensitive => l.lower(i),
        }
    }
    let mut by_name: HashMap<&str, usize> = HashMap::with_capacity(b.len());
    for i in 0..b.len() {
        if !b.item(i).is_removed() {
            by_name.insert(key(b, i, case), i);
        }
    }
    let mut marks_a = vec![CompareMark::Same; a.len()];
    let mut marks_b = vec![CompareMark::OnlyHere; b.len()];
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
        } else if item.modified - other.modified > TIME_TOLERANCE {
            (CompareMark::Newer, CompareMark::Older)
        } else if other.modified - item.modified > TIME_TOLERANCE {
            (CompareMark::Older, CompareMark::Newer)
        } else if item.size != other.size {
            (CompareMark::Different, CompareMark::Different)
        } else {
            (CompareMark::Same, CompareMark::Same)
        };
        *mark = here;
        marks_b[j] = there;
    }
    for (j, mark) in marks_b.iter_mut().enumerate() {
        if b.item(j).is_removed() {
            *mark = CompareMark::Same;
        }
    }
    (marks_a, marks_b)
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
            _ => {}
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
        let (ma, mb) = compare(&a, &b, PathCase::Sensitive);
        use CompareMark::*;
        assert_eq!(ma, [Same, Newer, OnlyHere, Different]);
        assert_eq!(mb, [Same, Older, Different, OnlyHere]);
        assert_eq!(counts(&ma, &[0, 1, 2, 3]), CompareCounts { only_here: 1, newer: 1, older: 0, different: 1 });
    }

    #[test]
    fn names_match_case_insensitively_on_windows() {
        let a = listing(&[("Readme.TXT", 1, 1, false)]);
        let b = listing(&[("readme.txt", 1, 1, false)]);
        assert_eq!(compare(&a, &b, PathCase::Insensitive).0, [CompareMark::Same]);
        assert_eq!(compare(&a, &b, PathCase::Sensitive).0, [CompareMark::OnlyHere]);
    }

    #[test]
    fn folders_compare_by_existence() {
        let a = listing(&[("dir", 0, 1, true), ("x", 0, 1, true)]);
        let b = listing(&[("dir", 0, 999, true), ("x", 3, 1, false)]);
        let (ma, _) = compare(&a, &b, PathCase::Sensitive);
        assert_eq!(ma, [CompareMark::Same, CompareMark::Different]);
    }
}

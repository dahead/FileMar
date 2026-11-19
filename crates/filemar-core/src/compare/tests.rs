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
    let a = listing(&[("same", 1, 100, false), ("new", 1, 200, false), ("only", 1, 1, false), ("size", 5, 50, false)]);
    let b =
        listing(&[("same", 1, 101, false), ("new", 1, 100, false), ("size", 6, 50, false), ("theirs", 1, 1, false)]);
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
    let a = listing(&[("copy", 4, 1, false), ("edit", 4, 500, false), ("tweak", 4, 7, false), ("big", 4, 1, false)]);
    let b = listing(&[("copy", 4, 900, false), ("edit", 4, 1, false), ("tweak", 4, 7, false), ("big", 6, 1, false)]);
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

#[test]
fn folders_wait_for_their_contents_only_when_asked() {
    let a = listing(&[("dir", 0, 1, true), ("f", 1, 1, false)]);
    let b = listing(&[("dir", 0, 999, true), ("f", 1, 1, false)]);
    let plain = CompareOptions::default();
    assert!(compare(&a, &b, PathCase::Sensitive, plain).pending_folders.is_empty());
    let deep = CompareOptions { subfolders: true, ..plain };
    let mut c = compare(&a, &b, PathCase::Sensitive, deep);
    assert_eq!(c.pending_folders, [(0, 0)]);
    assert_eq!(c.a, [CompareMark::Same, CompareMark::Same], "the same until the contents say otherwise");
    c.settle((0, 0), false);
    assert_eq!((c.a[0], c.b[0]), (CompareMark::Different, CompareMark::Different));
}

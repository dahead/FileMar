use super::*;
use crate::listing::{ATTR_DIRECTORY, ItemMeta};
use chrono::TimeZone;

#[test]
fn wildcards() {
    assert!(wildcard_match(b"*.txt", b"notes.txt"));
    assert!(wildcard_match(b"f?le*", b"file_001.rs"));
    assert!(!wildcard_match(b"*.txt", b"notes.txt.bak"), "wildcards match the whole name");
    assert!(wildcard_match("gr??e.txt".as_bytes(), "grüße.txt".as_bytes()), "? matches one character");
    assert!(!wildcard_match(b"a?", b"a"));
    assert!(wildcard_match(b"*", b""));
    assert!(wildcard_match(b"a*", b"a*b"), "a * in the name does not end the wildcard");
    assert!(wildcard_match(b"*b", b"a*b"));
}

#[test]
fn greek_capitals_match_names_lowercased_per_character() {
    // The listing lowercases per character: "ΟΔΟΣ" is stored as "οδοσ", not "οδος".
    let mut l = Listing::default();
    l.push_str("ΟΔΟΣ.txt", ItemMeta::default());
    assert!(TextFilter::new("ΟΔΟΣ").unwrap().matches(l.lower(0)));
}

#[test]
fn text_filter_modes() {
    let sub = TextFilter::new("  Port ").unwrap();
    assert!(sub.matches("report.pdf"));
    let wild = TextFilter::new("R*.PDF").unwrap();
    assert!(wild.matches("report.pdf"));
    assert!(!wild.matches("xreport.pdf"));
    assert!(TextFilter::new("   ").is_none());
}

#[test]
fn name_patterns_match_any_part() {
    let patterns = NamePatterns::new("*.JPG; *.png ;").unwrap();
    assert!(patterns.matches("a.png") && patterns.matches("b.jpg") && !patterns.matches("c.gif"));
}

#[test]
fn name_patterns_need_a_pattern() {
    assert!(NamePatterns::new(" ; ").is_none());
}

fn sample() -> Listing {
    let mut l = Listing::default();
    let now = Local::now().timestamp();
    l.push_str("big.iso", ItemMeta { size: 2 << 30, modified: now, ..Default::default() });
    l.push_str("old.txt", ItemMeta { size: 10, modified: 1_000_000, ..Default::default() });
    l.push_str("new.txt", ItemMeta { size: 10, modified: now, ..Default::default() });
    l.push_str("folder.txt", ItemMeta { attrs: ATTR_DIRECTORY, modified: now, ..Default::default() });
    l
}

fn run(l: &Listing, text: &str, quick: QuickFilter) -> Vec<u32> {
    let all: Vec<u32> = (0..l.len() as u32).collect();
    filter_indices(l, &all, &Filter::new(l, text, &quick))
}

#[test]
fn quick_filters_combine_with_text() {
    let l = sample();
    assert_eq!(run(&l, "", QuickFilter::default()), [0, 1, 2, 3]);
    assert_eq!(run(&l, "", QuickFilter { min_size: MinSize::OneGb, ..Default::default() }), [0]);
    assert_eq!(run(&l, "", QuickFilter { age: Age::Today, ..Default::default() }), [0, 2, 3]);
    assert_eq!(run(&l, "", QuickFilter { kind: Kind::Folders, ..Default::default() }), [3]);
    let txt = QuickFilter { extension: Some("txt".into()), ..Default::default() };
    assert_eq!(run(&l, "", txt.clone()), [1, 2], "folders have no extension");
    assert_eq!(run(&l, "new", txt), [2]);
    let missing = QuickFilter { extension: Some("pdf".into()), ..Default::default() };
    assert!(run(&l, "", missing).is_empty());
}

#[test]
fn age_cutoffs() {
    let wednesday = NaiveDate::from_ymd_opt(2026, 11, 4).unwrap();
    let local = |y, m, d| {
        Local.from_local_datetime(&NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(0, 0, 0).unwrap()).unwrap()
    };
    assert_eq!(Age::ThisWeek.cutoff(wednesday), Some(local(2026, 11, 2).timestamp()));
    assert_eq!(Age::ThisMonth.cutoff(wednesday), Some(local(2026, 11, 1).timestamp()));
    assert_eq!(Age::ThisYear.cutoff(wednesday), Some(local(2026, 1, 1).timestamp()));
    assert_eq!(Age::Any.cutoff(wednesday), None);
}

#[test]
fn most_frequent_extensions() {
    let l = sample();
    assert_eq!(top_extensions(&l, 15), [("txt".to_owned(), 2), ("iso".to_owned(), 1)]);
}

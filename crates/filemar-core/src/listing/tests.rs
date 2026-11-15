use super::*;

fn file(size: u64) -> ItemMeta {
    ItemMeta { size, ..Default::default() }
}

fn dir() -> ItemMeta {
    ItemMeta { attrs: ATTR_DIRECTORY, ..Default::default() }
}

#[test]
fn names_extensions_and_lowercase() {
    let mut l = Listing::default();
    l.push_str("Report.PDF", file(1));
    l.push_str(".gitignore", file(2));
    l.push_str("my.folder", dir());
    l.push_str("Ärger.Tar.GZ", file(3));
    assert_eq!(l.name(0), "Report.PDF");
    assert_eq!(l.lower(0), "report.pdf");
    assert_eq!(l.ext(0), "pdf");
    assert_eq!(l.ext(1), "", "a leading dot is a hidden-file name, not an extension");
    assert_eq!(l.ext(2), "", "folders have no extension");
    assert_eq!(l.lower(3), "ärger.tar.gz");
    assert_eq!(l.ext(3), "gz");
    assert_eq!(l.extensions().name(l.item(0).ext_id), "pdf");
}

#[test]
fn utf16_names() {
    let mut l = Listing::default();
    let name: Vec<u16> = "Grüße.txt".encode_utf16().collect();
    l.push_utf16(&name, file(0));
    assert_eq!(l.name(0), "Grüße.txt");
    assert_eq!(l.ext(0), "txt");
}

#[test]
fn append_remaps_offsets_and_extensions() {
    let mut a = Listing::default();
    a.push_str("a.txt", file(1));
    let mut b = Listing::default();
    b.push_str("b.rs", file(2));
    b.push_str("c.txt", file(3));
    a.append(b);
    assert_eq!(a.len(), 3);
    assert_eq!(a.name(1), "b.rs");
    assert_eq!(a.ext(1), "rs");
    assert_eq!(a.ext(2), "txt");
    assert_eq!(a.item(0).ext_id, a.item(2).ext_id);
}

#[cfg(unix)]
#[test]
fn non_unicode_names_are_kept_exactly() {
    use std::os::unix::ffi::OsStrExt;
    let raw = OsStr::from_bytes(b"bad\xffname.txt");
    let mut l = Listing::default();
    l.push_str("first", file(0));
    l.push_os(raw, file(0));
    assert_eq!(l.os_name(1), raw);
    assert_eq!(l.os_name(0), OsStr::new("first"));
    assert!(l.name(1).contains('\u{FFFD}'));
}

#[test]
fn extension_ranks_sort_alphabetically() {
    let mut e = Extensions::default();
    let z = e.intern("zip");
    let a = e.intern("avi");
    let ranks = e.ranks();
    assert!(ranks[0] < ranks[a as usize], "no extension sorts first");
    assert!(ranks[a as usize] < ranks[z as usize]);
}

#[test]
fn memory_per_item_stays_small() {
    // 100k items must stay below 20 MB including both name arenas (PLAN.md §1.4).
    assert!(size_of::<FileItem>() <= 56, "FileItem is {} bytes", size_of::<FileItem>());
    let mut l = Listing::with_capacity(100_000);
    for i in 0..100_000 {
        l.push_str(&format!("report_{}_{i:05}.pdf", i % 100), file(i));
    }
    assert!(l.heap_bytes() < 20 << 20, "{} bytes", l.heap_bytes());
}

#[test]
fn lowercase_that_changes_length_keeps_both_names() {
    // "İ" (2 bytes) lowercases to "i̇" (3 bytes); the next item must still read its own names.
    let mut l = Listing::default();
    l.push_str("İSTANBUL.txt", file(0));
    l.push_str("Next.md", file(1));
    assert_eq!((l.name(0), l.lower(0)), ("İSTANBUL.txt", "i̇stanbul.txt"));
    assert_eq!((l.name(1), l.lower(1), l.ext(1)), ("Next.md", "next.md", "md"));
}

#[test]
fn appended_batches_keep_their_names() {
    let mut a = Listing::default();
    a.push_str("A.txt", file(0));
    let mut b = Listing::default();
    b.push_str("B.PNG", file(1));
    a.append(b);
    assert_eq!((a.name(1), a.lower(1), a.ext(1)), ("B.PNG", "b.png", "png"));
}

#[test]
fn overlong_name_is_cut_at_a_character_boundary() {
    let mut l = Listing::default();
    l.push_str(&"ä".repeat(40_000), file(0));
    l.push_str("after", file(1));
    assert!(l.name(0).len() <= u16::MAX as usize && l.name(0).chars().all(|c| c == 'ä'));
    assert_eq!(l.name(1), "after");
}

#[test]
fn same_names_ignores_metadata_but_not_order() {
    let listing = |names: &[&str], size: u64| {
        let mut l = Listing::default();
        for name in names {
            l.push_str(name, file(size));
        }
        l
    };
    let ab = listing(&["a", "b"], 1);
    assert!(ab.same_names(&listing(&["a", "b"], 9)), "new sizes and times keep the indices");
    assert!(!ab.same_names(&listing(&["b", "a"], 1)), "another order moves the indices");
    assert!(!ab.same_names(&listing(&["a"], 1)));
    assert!(!ab.same_names(&listing(&["a", "bc"], 1)));
}

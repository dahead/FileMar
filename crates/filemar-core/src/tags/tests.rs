use super::index::TagIndex;
use super::*;
use crate::paths::PathCase;

fn list(names: &[&str]) -> Vec<TagDef> {
    names.iter().map(|n| TagDef { name: (*n).to_owned(), color: gray() }).collect()
}

#[test]
fn names_are_trimmed_and_empty_ones_dropped() {
    assert_eq!(names(" a, b ,,c,").collect::<Vec<_>>(), ["a", "b", "c"]);
    assert_eq!(names("").count(), 0);
}

#[test]
fn edit_adds_once_and_keeps_order() {
    assert_eq!(edit(None, "Red", true).as_deref(), Some("Red"));
    assert_eq!(edit(Some("a,b"), "c", true).as_deref(), Some("a,b,c"));
    assert_eq!(edit(Some("a,b,a"), "b", true).as_deref(), Some("a,b"), "duplicates are dropped");
}

#[test]
fn edit_removing_the_last_tag_removes_the_value() {
    assert_eq!(edit(Some("a,b"), "a", false).as_deref(), Some("b"));
    assert_eq!(edit(Some("a"), "a", false), None);
    assert_eq!(edit(None, "a", false), None);
}

#[test]
fn renamed_replaces_and_merges() {
    assert_eq!(renamed("a,b", "a", "x").as_deref(), Some("x,b"));
    assert_eq!(renamed("a,b", "a", "b").as_deref(), Some("b"), "merging into an existing tag");
    assert_eq!(renamed("a,b", "c", "x"), None, "untouched without the old tag");
}

#[test]
fn invalid_names_are_reported() {
    assert!(invalid_name("Work").is_none());
    assert!(invalid_name("  ").is_some());
    assert!(invalid_name("a,b").is_some());
    assert!(invalid_name(&"x".repeat(MAX_NAME + 1)).is_some());
}

#[test]
fn mask_follows_list_positions() {
    let l = list(&["a", "b", "c"]);
    assert_eq!(mask(&l, "c,a,unknown"), 0b101);
    assert_eq!(mask(&l, ""), 0);
}

#[test]
fn add_missing_appends_unknown_tags_in_gray() {
    let mut l = list(&["a"]);
    assert!(add_missing(&mut l, "a,new"));
    assert_eq!(l.last(), Some(&TagDef { name: "new".into(), color: gray() }));
    assert!(!add_missing(&mut l, "new"));
}

#[test]
fn defaults_are_finders_seven_colors() {
    let d = defaults();
    assert_eq!(d.len(), 7);
    assert_eq!(d[0].color, PALETTE[0].1);
    assert_eq!(d[6].color, gray());
}

#[test]
fn memory_store_round_trip() {
    let s = MemoryTags::default();
    let p = Path::new("/x");
    s.write(p, Some("a")).unwrap();
    assert_eq!(s.read(p).unwrap().as_deref(), Some("a"));
    s.write(p, Some("")).unwrap();
    assert_eq!(s.read(p).unwrap(), None);
}

#[test]
fn index_set_and_query() {
    let mut i = TagIndex::new(PathCase::Sensitive);
    assert!(i.set(Path::new("/d/x"), Some("a,b")));
    assert!(!i.set(Path::new("/d/x"), Some("a,b")), "same value: no change");
    i.set(Path::new("/d/y"), Some("b"));
    assert_eq!(i.paths_with("b"), [Path::new("/d/x"), Path::new("/d/y")]);
    assert!(i.set(Path::new("/d/x"), None));
    assert_eq!(i.len(), 1);
}

#[test]
fn index_sync_folder_forgets_untagged_children_only() {
    let mut i = TagIndex::new(PathCase::Sensitive);
    i.set(Path::new("/d/x"), Some("a"));
    i.set(Path::new("/d/sub/z"), Some("a"));
    i.set(Path::new("/e/w"), Some("a"));
    assert!(i.sync_folder(Path::new("/d"), [("y", "b")]));
    assert_eq!(i.get(Path::new("/d/x")), None);
    assert_eq!(i.get(Path::new("/d/y")), Some("b"));
    assert_eq!(i.get(Path::new("/d/sub/z")), Some("a"), "deeper items stay");
    assert_eq!(i.get(Path::new("/e/w")), Some("a"));
}

#[test]
fn index_moves_and_removes_folders_with_their_items() {
    let mut i = TagIndex::new(PathCase::Sensitive);
    i.set(Path::new("/a/x"), Some("t"));
    i.set(Path::new("/a/x/y"), Some("t"));
    i.set(Path::new("/a/xy"), Some("t"));
    i.move_path(Path::new("/a/x"), Path::new("/b/z"));
    assert_eq!(i.get(Path::new("/b/z")), Some("t"));
    assert_eq!(i.get(Path::new("/b/z/y")), Some("t"));
    assert_eq!(i.get(Path::new("/a/xy")), Some("t"), "a sibling with a common prefix stays");
    i.remove(Path::new("/b"));
    assert_eq!(i.len(), 1);
}

#[test]
fn index_is_case_insensitive_on_windows_and_keeps_the_path() {
    let mut i: TagIndex = serde_json::from_str(r#"{"C:\\Data\\A.txt":"x"}"#).unwrap();
    i.set_case(PathCase::Insensitive);
    assert_eq!(i.get(Path::new("c:\\data\\a.TXT")), Some("x"));
    assert_eq!(i.paths_with("x"), [Path::new("C:\\Data\\A.txt")]);
    assert_eq!(serde_json::to_string(&i).unwrap(), r#"{"C:\\Data\\A.txt":"x"}"#);
}

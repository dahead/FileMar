//! Tests of the store.

use super::*;
use std::path::Path;

fn tags(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| s.to_string()).collect()
}

#[test]
fn the_first_start_has_the_color_tags_and_they_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::load(dir.path(), |s| format!("[{s}]")).unwrap();
    assert!(store.first_start);
    assert_eq!(store.tags[0].name, "[Red]");
    let work = store.add_tag("Work", 0x123456);
    store.set_item("/a/b.txt", tags(&["Work", "[Red]"]));
    store.save_tags().unwrap();
    store.save_index().unwrap();
    let again = Store::load(dir.path(), |s| s.to_owned()).unwrap();
    assert!(!again.first_start);
    assert_eq!(again.tag("Work"), Some(&work));
    assert_eq!(again.items(Some("[Red]")), ["/a/b.txt"]);
    assert_eq!(again.next_id, work.id + 1);
}

#[test]
fn a_folder_read_replaces_what_the_index_knew_of_that_folder() {
    // Index keys are native paths (`\` on Windows), as the plugin gets them.
    let p = |s: &str| s.replace('/', std::path::MAIN_SEPARATOR_STR);
    let mut store = Store::default();
    for item in ["/w/a", "/w/b", "/w/sub/c", "/w/unread"] {
        store.set_item(&p(item), tags(&["Red"]));
    }
    let found = [(p("/w/b"), tags(&["Blue"]))];
    let (folder, unread) = (p("/w"), [p("/w/unread")]);
    assert!(store.reconcile_folder(Path::new(&folder), &found, &unread));
    assert_eq!(store.items(None), [p("/w/b"), p("/w/sub/c"), p("/w/unread")]);
    assert!(!store.reconcile_folder(Path::new(&folder), &found, &unread));
}

#[test]
fn renaming_and_deleting_follow_the_index() {
    let mut store = Store::default();
    store.add_tag("Red", 1);
    store.set_item("/a", tags(&["Red", "Work"]));
    store.set_item("/b", tags(&["Red"]));
    // The definitions change at once; the index only says what the files say, and follows them one by one.
    store.rename("Red", "Urgent");
    assert!(store.tag("Urgent").is_some() && store.tag("Red").is_none());
    assert_eq!(store.index["/a"], tags(&["Red", "Work"]), "this file was not changed (yet)");
    store.set_item("/a", tags(&["Urgent", "Work"]));
    assert!(store.delete("Urgent").is_some());
    assert_eq!(store.items(None), ["/a", "/b"], "a file that kept the tag is still known to have it");
}

#[test]
fn names_with_commas_are_refused() {
    assert!(invalid_name("a,b").is_some() && invalid_name(" ").is_some() && invalid_name("Work").is_none());
}

/// Any error reading `tags.tsv` counted as the first start: the default tags were written over the user's.
#[cfg(unix)]
#[test]
fn an_unreadable_tags_file_is_no_first_start() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("tags.tsv");
    std::fs::write(&file, "7\tWork\t#123456\n").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&file).is_ok() {
        return; // root reads everything
    }
    assert!(Store::load(dir.path(), |s| s.to_owned()).is_err());
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();

    // Bytes that are no text cost their line only.
    std::fs::write(&file, b"7\tWork\t#123456\n8\t\xFF\xFE\t#000000\n9\tHome\t#654321\n").unwrap();
    let store = Store::load(dir.path(), |s| s.to_owned()).unwrap();
    assert!(store.tag("Work").is_some() && store.tag("Home").is_some() && !store.first_start);
}

/// Listing a tag forgot every item of a volume that was not mounted: a missing path counted as "has no tags".
#[test]
fn items_of_a_volume_that_is_away_stay_in_the_index() {
    let dir = tempfile::tempdir().unwrap();
    let here = dir.path().join("here.txt");
    std::fs::write(&here, "").unwrap();
    let deleted = dir.path().join("deleted.txt");
    let away = dir.path().join("stick/photo.jpg"); // its folder is not there
    assert_eq!(look(&deleted), Seen::Gone);
    assert_eq!(look(&away), Seen::Unknown);
    assert_eq!(look(&here), Seen::Tags(Vec::new()), "there, without tags");

    let mut store = Store::default();
    let key = |p: &Path| p.to_string_lossy().into_owned();
    for path in [&here, &deleted, &away] {
        store.set_item(&key(path), tags(&["Red"]));
    }
    let seen = [&here, &deleted, &away].map(|p| (key(p), look(p))).to_vec();
    assert!(store.learn(seen));
    assert_eq!(store.items(None), [key(&away)]);
}

#[test]
fn folder_entries_are_the_direct_children_only() {
    let mut store = Store::default();
    let sep = std::path::MAIN_SEPARATOR;
    for path in ["/w/a", "/w/b/c", "/w/z", "/wx/a", "/v/a"] {
        store.set_item(&path.replace('/', &sep.to_string()), tags(&["Red"]));
    }
    let folder = format!("{sep}w");
    let names: Vec<&str> = store.folder_entries(&folder).map(|(_, n, _)| n).collect();
    assert_eq!(names, ["a", "z"]);
    let root: Vec<&str> = store.folder_entries(&sep.to_string()).map(|(_, n, _)| n).collect();
    assert!(root.is_empty());
}

#[test]
fn reconciling_a_folder_leaves_the_rest_of_the_index_alone_and_counts_take_one_pass() {
    let mut store = Store::default();
    let sep = std::path::MAIN_SEPARATOR;
    let p = |s: &str| s.replace('/', &sep.to_string());
    for path in ["/w/a", "/w/b", "/w/sub/c", "/wx/d", "/v/e"] {
        store.set_item(&p(path), tags(&["Red"]));
    }
    store.set_item(&p("/v/f"), tags(&["Red", "Blue"]));
    let found = vec![(p("/w/b"), tags(&["Blue"])), (p("/w/new"), tags(&["Red"]))];
    assert!(store.reconcile_folder(Path::new(&p("/w")), &found, &[]));
    let paths: Vec<String> = store.index.keys().cloned().collect();
    assert_eq!(paths, ["/v/e", "/v/f", "/w/b", "/w/new", "/w/sub/c", "/wx/d"].map(p));
    let counts = store.counts();
    assert_eq!((counts["Red"], counts["Blue"]), (5, 2));
}

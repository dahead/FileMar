use super::*;
use std::path::Path;

fn write(base: &Path, name: &str, data: &[u8]) {
    let path = base.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, data).unwrap();
}

/// The groups as names relative to `base`.
fn names(outcome: &Outcome, base: &Path) -> Vec<Vec<String>> {
    let rel = |p: &str| Path::new(p).strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
    outcome.groups.iter().map(|g| g.files.iter().map(|f| rel(&f.path)).collect()).collect()
}

fn root(base: &Path) -> Vec<String> {
    vec![base.to_string_lossy().into_owned()]
}

#[test]
fn finds_files_with_the_same_contents_most_wasted_first() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path();
    let large = vec![3u8; (HEAD as usize) * 3];
    let mut large_other = large.clone();
    large_other[(HEAD as usize) * 2] = 4; // the same first 64 KiB, other contents
    write(base, "a/large", &large);
    write(base, "b/large copy", &large);
    write(base, "c/large other", &large_other);
    write(base, "small1", b"hello");
    write(base, "x/small2", b"hello");
    write(base, "y/small3", b"hello");
    write(base, "same size", b"world");
    write(base, "unique", b"only once here");
    write(base, "empty1", b"");
    write(base, "empty2", b"");
    let mut stages: Vec<Stage> = Vec::new();
    let outcome = find(&root(base), &Options::default(), 42, &mut |s| {
        stages.push(s);
        true
    })
    .unwrap();
    assert_eq!(names(&outcome, base), [vec!["a/large", "b/large copy"], vec!["small1", "x/small2", "y/small3"]]);
    assert_eq!(outcome.groups[0].wasted(), large.len() as u64);
    assert_eq!(outcome.groups[1].wasted(), 10);
    assert_eq!((outcome.files, outcome.unreadable), (8, 0), "empty files are not looked at");
    let Some(Stage::Comparing { done, total }) = stages.iter().rev().find(|s| matches!(s, Stage::Comparing { .. }))
    else {
        panic!("no checksum progress: {stages:?}");
    };
    assert!(done <= total && *total > 0);
    assert!(matches!(stages.last(), Some(Stage::Verifying { done: 1, total: 2 })));
}

#[test]
fn options_narrow_the_search() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path();
    write(base, "one/a.bin", b"0123456789");
    write(base, "two/a.bin", b"0123456789");
    write(base, "one/b.tmp", b"abc");
    write(base, "two/b.tmp", b"abc");
    let all = find(&root(base), &Options::default(), 1, &mut |_| true).unwrap();
    assert_eq!(all.groups.len(), 2);
    let o = Options { min_size: 4, ..Options::default() };
    assert_eq!(names(&find(&root(base), &o, 1, &mut |_| true).unwrap(), base), [vec!["one/a.bin", "two/a.bin"]]);
    let o = Options { skip: Patterns::parse("*.bin"), ..Options::default() };
    assert_eq!(names(&find(&root(base), &o, 1, &mut |_| true).unwrap(), base), [vec!["one/b.tmp", "two/b.tmp"]]);
    // Two folders scanned side by side.
    let roots = vec![base.join("one").to_string_lossy().into_owned(), base.join("two").to_string_lossy().into_owned()];
    assert_eq!(find(&roots, &Options::default(), 1, &mut |_| true).unwrap().groups.len(), 2);
    let roots = vec![base.join("one").to_string_lossy().into_owned()];
    assert!(find(&roots, &Options::default(), 1, &mut |_| true).unwrap().groups.is_empty());
}

#[test]
fn hard_links_are_one_file() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path();
    write(base, "a", b"linked contents");
    std::fs::hard_link(base.join("a"), base.join("b")).unwrap();
    assert!(find(&root(base), &Options::default(), 1, &mut |_| true).unwrap().groups.is_empty());
    write(base, "c", b"linked contents");
    let outcome = find(&root(base), &Options::default(), 1, &mut |_| true).unwrap();
    assert_eq!(outcome.groups.len(), 1);
    let group = &names(&outcome, base)[0];
    assert_eq!(group.len(), 2, "one name of the linked file and the copy: {group:?}");
    assert!(group.contains(&"c".to_owned()));
}

/// One file reached by two paths (here a folder and a link to it; the same with a bind mount or a `subst` drive):
/// it has one hard link, and deleting "the copy" would delete the file.
#[cfg(unix)]
#[test]
fn one_file_reached_by_two_paths_is_one_file() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path();
    std::fs::create_dir(base.join("real")).unwrap();
    write(&base.join("real"), "a", b"only once on the disk");
    std::os::unix::fs::symlink(base.join("real"), base.join("link")).unwrap();
    let roots =
        vec![base.join("real").to_string_lossy().into_owned(), format!("{}/", base.join("link").to_string_lossy())];
    let outcome = find(&roots, &Options::default(), 1, &mut |_| true).unwrap();
    assert_eq!(outcome.files, 2, "the file is found below both roots");
    assert!(outcome.groups.is_empty(), "{:?}", outcome.groups);
}

#[test]
fn the_reporter_cancels() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path();
    for i in 0..3 {
        write(base, &format!("f{i}"), b"same");
    }
    let mut calls = 0;
    let cancelled = find(&root(base), &Options::default(), 1, &mut |s| {
        calls += 1;
        !matches!(s, Stage::Verifying { .. })
    });
    assert_eq!(cancelled, Err(Cancelled));
    assert!(calls > 0);
}

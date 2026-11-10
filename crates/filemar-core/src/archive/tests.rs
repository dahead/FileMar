use super::*;
use crate::control::Control;
use crate::file_ops::Progress;
use std::fs;
use std::io::Write;

/// Builds a test archive with raw entry names (to include unsafe names).
fn make_zip(path: &Path, entries: &[(&str, &str)]) {
    let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
    for (name, content) in entries {
        if name.ends_with('/') {
            zip.add_directory(*name, zip::write::SimpleFileOptions::default()).unwrap();
        } else {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
    }
    zip.finish().unwrap();
}

#[test]
fn browse_with_implicit_folders() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.zip");
    make_zip(&a, &[("readme.txt", "r"), ("docs/guide/one.md", "1"), ("empty/", "")]);
    let index = ArchiveIndex::open(&a).unwrap();
    let root: Vec<&str> = index.children("").unwrap().iter().map(|e| e.path.as_str()).collect();
    assert_eq!(root.len(), 3, "{root:?}");
    assert!(root.contains(&"docs"));
    let guide = index.listing("DOCS/").unwrap();
    assert_eq!(guide.len(), 1);
    assert_eq!(guide.name(0), "guide");
    assert!(guide.item(0).is_dir());
    assert!(index.children("missing").is_err());
}

#[test]
fn virtual_paths() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.zip");
    make_zip(&a, &[("x/y.txt", "")]);
    let (archive, inner) = split_archive_path(&a.join("x").join("deeper")).unwrap();
    assert_eq!(archive, a);
    assert_eq!(inner, "x/deeper");
    assert_eq!(split_archive_path(&a).unwrap().1, "");
    assert!(split_archive_path(dir.path()).is_none());
}

#[test]
fn extract_guards_against_zip_slip_and_never_overwrites() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.zip");
    make_zip(&a, &[("../evil.txt", "x"), ("ok/file.txt", "new"), ("keep.txt", "new")]);
    let target = dir.path().join("out");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("keep.txt"), "old").unwrap();
    let r = extract(&a, &[], &target, false, &Control::new()).unwrap();
    assert!(!dir.path().join("evil.txt").exists());
    assert_eq!(fs::read_to_string(target.join("ok/file.txt")).unwrap(), "new");
    assert_eq!(fs::read_to_string(target.join("keep.txt")).unwrap(), "old");
    assert_eq!(r.files, 1);
    assert_eq!(r.skipped, ["keep.txt"], "unsafe entries are not even listed");
}

#[test]
fn extract_selected_items_and_here() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("pack.zip");
    make_zip(&a, &[("docs/a.txt", "a"), ("docs/sub/b.txt", "b"), ("other.txt", "o")]);
    let target = dir.path().join("t");
    let r = extract(&a, &["docs/sub".into()], &target, true, &Control::new()).unwrap();
    assert_eq!(fs::read_to_string(target.join("sub/b.txt")).unwrap(), "b");
    assert!(!target.join("a.txt").exists());
    assert_eq!(r.created, [fs::canonicalize(&target).unwrap().join("sub")]);

    let (folder, _) = extract_here(&a, &Control::new(), &Progress::default()).unwrap();
    assert_eq!(folder, dir.path().join("pack"));
    let (second, _) = extract_here(&a, &Control::new(), &Progress::default()).unwrap();
    assert_eq!(second, dir.path().join("pack (2)"));
    assert_eq!(fs::read_to_string(second.join("docs/a.txt")).unwrap(), "a");
}

#[test]
fn compress_and_read_back() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("project");
    fs::create_dir_all(src.join("empty")).unwrap();
    fs::create_dir_all(src.join("src")).unwrap();
    fs::write(src.join("src/main.rs"), "fn main() {}").unwrap();
    let name = archive_name(dir.path(), std::slice::from_ref(&src), ArchiveFormat::Zip);
    assert_eq!(name, dir.path().join("project.zip"));
    compress(std::slice::from_ref(&src), &name, ArchiveFormat::Zip, None, &Control::new(), &Progress::default())
        .unwrap();
    assert_eq!(
        archive_name(dir.path(), std::slice::from_ref(&src), ArchiveFormat::Zip),
        dir.path().join("project (2).zip")
    );

    let index = ArchiveIndex::open(&name).unwrap();
    let paths: Vec<&str> = index.entries.iter().map(|e| e.path.as_str()).collect();
    assert!(paths.contains(&"project/empty"), "{paths:?}");
    assert!(paths.contains(&"project/src/main.rs"));
    let out = dir.path().join("out");
    extract(&name, &[], &out, false, &Control::new()).unwrap();
    assert_eq!(fs::read_to_string(out.join("project/src/main.rs")).unwrap(), "fn main() {}");
}

#[test]
fn cancelled_compression_leaves_no_partial_archive() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("f.txt"), "x").unwrap();
    let control = Control::new();
    control.cancel();
    let target = dir.path().join("f.zip");
    assert!(
        compress(&[dir.path().join("f.txt")], &target, ArchiveFormat::Zip, None, &control, &Progress::default())
            .is_err()
    );
    assert!(!target.exists());
}

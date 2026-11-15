use super::*;
use crate::control::Control;
use crate::file_ops::{PortableFiles, Progress};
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
    let index = ArchiveIndex::open(&a, &|| false).unwrap();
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
    let r = extract(&a, &[], &target, false, &Control::new(), &PortableFiles).unwrap();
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
    let r = extract(&a, &["docs/sub".into()], &target, true, &Control::new(), &PortableFiles).unwrap();
    assert_eq!(fs::read_to_string(target.join("sub/b.txt")).unwrap(), "b");
    assert!(!target.join("a.txt").exists());
    assert_eq!(r.created, [target.join("sub")]);

    let (folder, _) = extract_here(&a, &Control::new(), &Progress::default(), &PortableFiles).unwrap();
    assert_eq!(folder, dir.path().join("pack"));
    let (second, _) = extract_here(&a, &Control::new(), &Progress::default(), &PortableFiles).unwrap();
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
    compress(
        std::slice::from_ref(&src),
        &name,
        ArchiveFormat::Zip,
        None,
        &Control::new(),
        &Progress::default(),
        &PortableFiles,
    )
    .unwrap();
    assert_eq!(
        archive_name(dir.path(), std::slice::from_ref(&src), ArchiveFormat::Zip),
        dir.path().join("project (2).zip")
    );

    let index = ArchiveIndex::open(&name, &|| false).unwrap();
    let paths: Vec<&str> = index.entries.iter().map(|e| e.path.as_str()).collect();
    assert!(paths.contains(&"project/empty"), "{paths:?}");
    assert!(paths.contains(&"project/src/main.rs"));
    let out = dir.path().join("out");
    extract(&name, &[], &out, false, &Control::new(), &PortableFiles).unwrap();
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
        compress(
            &[dir.path().join("f.txt")],
            &target,
            ArchiveFormat::Zip,
            None,
            &control,
            &Progress::default(),
            &PortableFiles
        )
        .is_err()
    );
    assert!(!target.exists());
}

/// `Readme` and `README` were one entry: extracting one wrote both, folders `a/` and `A/` merged.
#[test]
fn names_differ_by_case() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.zip");
    make_zip(&a, &[("Readme", "mixed"), ("README", "upper"), ("a/x.txt", "x"), ("A/y.txt", "y"), ("Docs/z.txt", "z")]);
    let index = ArchiveIndex::open(&a, &|| false).unwrap();
    let names = |folder: &str| -> Vec<String> {
        let mut names: Vec<_> = index.children(folder).unwrap().iter().map(|e| e.path.clone()).collect();
        names.sort();
        names
    };
    assert_eq!(names(""), ["A", "Docs", "README", "Readme", "a"]);
    assert_eq!(names("a"), ["a/x.txt"]);
    assert_eq!(names("A"), ["A/y.txt"]);
    assert_eq!(index.subtree("Readme").len(), 1);
    // A typed path in another case still leads there, as long as it names one folder only.
    assert_eq!(names("docs"), ["Docs/z.txt"]);

    let out = dir.path().join("out");
    let r = extract(&a, &["Readme".into()], &out, false, &Control::new(), &PortableFiles).unwrap();
    assert_eq!((r.files, fs::read_to_string(out.join("Readme")).unwrap().as_str()), (1, "mixed"));
    assert!(!out.join("README").exists() || fs::read_to_string(out.join("README")).unwrap() == "mixed");
}

/// "Extract here" left its new, empty folder behind when the archive could not be read.
#[test]
fn an_unreadable_archive_leaves_no_folder() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("broken.zip");
    fs::write(&a, "this is no archive").unwrap();
    assert!(extract_here(&a, &Control::new(), &Progress::default(), &PortableFiles).is_err());
    assert!(!dir.path().join("broken").exists());
}

/// One file without read permission ended the whole compression and deleted the archive.
#[cfg(unix)]
#[test]
fn an_unreadable_file_is_reported_and_the_rest_is_stored() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    fs::create_dir_all(src.join("locked")).unwrap();
    fs::write(src.join("a.txt"), "a").unwrap();
    fs::write(src.join("secret.txt"), "s").unwrap();
    fs::write(src.join("locked/inside.txt"), "i").unwrap();
    fs::write(src.join("z.txt"), "z").unwrap();
    fs::set_permissions(src.join("secret.txt"), fs::Permissions::from_mode(0o000)).unwrap();
    fs::set_permissions(src.join("locked"), fs::Permissions::from_mode(0o000)).unwrap();
    if File::open(src.join("secret.txt")).is_ok() {
        return; // root reads everything
    }
    std::os::unix::fs::symlink("a.txt", src.join("link")).unwrap();
    for format in [ArchiveFormat::Zip, ArchiveFormat::TarGz, ArchiveFormat::TarZst] {
        let target = dir.path().join(format!("out{}", format.extension()));
        let sources = std::slice::from_ref(&src);
        let job = compress_job(sources, &target, format, None, &Control::new(), &Progress::default(), &PortableFiles);
        let mut reported: Vec<_> = job.outcome.errors.iter().map(|e| e.path.clone()).collect();
        reported.sort();
        let mut expected = vec![src.join("locked"), src.join("secret.txt")];
        if format == ArchiveFormat::Zip {
            expected.insert(0, src.join("link")); // a ZIP stores no links, and says so
        }
        assert_eq!(reported, expected, "{format:?}");
        assert_eq!(job.outcome.created, std::slice::from_ref(&target), "{format:?}");
        let index = ArchiveIndex::open(&target, &|| false).unwrap();
        let mut paths: Vec<&str> = index.entries.iter().map(|e| e.path.as_str()).collect();
        paths.sort_unstable();
        let mut stored = vec!["src", "src/a.txt", "src/locked", "src/z.txt"];
        if format != ArchiveFormat::Zip {
            stored.insert(2, "src/link");
        }
        assert_eq!(paths, stored, "{format:?}");
    }
    fs::set_permissions(src.join("locked"), fs::Permissions::from_mode(0o755)).unwrap();
}

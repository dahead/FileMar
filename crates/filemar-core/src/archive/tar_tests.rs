use super::*;
use crate::control::Control;
use crate::file_ops::{PortableFiles, Progress};
use std::fs;

/// A `.tar.gz` with `readme.txt` and `docs/guide/one.md` (the folders only implicit).
fn make_tar_gz(path: &Path) {
    let gz = flate2::write::GzEncoder::new(File::create(path).unwrap(), flate2::Compression::fast());
    let mut tar = ::tar::Builder::new(gz);
    for (name, content) in [("readme.txt", "r"), ("docs/guide/one.md", "1")] {
        let mut header = ::tar::Header::new_gnu();
        header.set_size(content.len() as u64);
        header.set_mode(0o644);
        header.set_mtime(1_700_000_000);
        header.set_cksum();
        tar.append_data(&mut header, name, content.as_bytes()).unwrap();
    }
    tar.into_inner().unwrap().finish().unwrap();
}

#[test]
fn a_tar_gz_opens_as_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.tar.gz");
    make_tar_gz(&a);
    let index = ArchiveIndex::open(&a, &|| false).unwrap();
    let mut root: Vec<&str> = index.children("").unwrap().iter().map(|e| e.path.as_str()).collect();
    root.sort_unstable();
    assert_eq!(root, ["docs", "readme.txt"]);
}

#[test]
fn a_tar_gz_path_leads_into_the_archive() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.tar.gz");
    make_tar_gz(&a);
    let (archive, inner) = split_archive_path(&a.join("docs")).unwrap();
    assert_eq!((archive, inner.as_str()), (a, "docs"));
}

#[test]
fn one_item_of_a_tar_gz_is_extracted() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.tar.gz");
    make_tar_gz(&a);
    let out = dir.path().join("out");
    let result = extract(&a, &["docs/guide".into()], &out, false, &Control::new(), &PortableFiles).unwrap();
    assert_eq!(fs::read_to_string(out.join("guide/one.md")).unwrap(), "1", "{result:?}");
}

#[test]
fn extract_here_names_the_folder_without_the_double_ending() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("photos.tar.gz");
    make_tar_gz(&a);
    let (folder, _) = extract_here(&a, &Control::new(), &Progress::default(), &PortableFiles).unwrap();
    assert_eq!(folder, dir.path().join("photos"));
}

/// A tar with raw entries: `(name, content)` files, `(name, "-> target")` symbolic links, `(name, "=> target")`
/// hard links; mode 755 for names ending in `.sh`.
fn make_tar(path: &Path, entries: &[(&str, &str)]) {
    let mut tar = ::tar::Builder::new(File::create(path).unwrap());
    for (name, content) in entries {
        let mut header = ::tar::Header::new_gnu();
        header.set_mode(if name.ends_with(".sh") { 0o755 } else { 0o644 });
        header.set_mtime(1_700_000_000);
        // Raw names: `Builder::append_data` refuses `..`.
        let raw = header.as_old_mut();
        raw.name[..name.len()].copy_from_slice(name.as_bytes());
        let link = content.strip_prefix("-> ").or(content.strip_prefix("=> "));
        match link {
            Some(target) => {
                let kind = if content.starts_with("->") { ::tar::EntryType::Symlink } else { ::tar::EntryType::Link };
                header.set_entry_type(kind);
                header.set_size(0);
                header.as_old_mut().linkname[..target.len()].copy_from_slice(target.as_bytes());
                header.set_cksum();
                tar.append(&header, std::io::empty()).unwrap();
            }
            None => {
                header.set_size(content.len() as u64);
                header.set_cksum();
                tar.append(&header, content.as_bytes()).unwrap();
            }
        }
    }
    tar.into_inner().unwrap();
}

/// The guard against paths that leave the target folder was tested for ZIP only.
#[test]
fn a_tar_cannot_write_outside_the_target() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.tar");
    make_tar(&a, &[("../evil.txt", "x"), ("/abs.txt", "x"), ("ok/../../evil2.txt", "x"), ("ok/fine.txt", "f")]);
    let out = dir.path().join("deep/out");
    let r = extract(&a, &[], &out, false, &Control::new(), &PortableFiles).unwrap();
    assert_eq!(fs::read_to_string(out.join("ok/fine.txt")).unwrap(), "f");
    assert!(!dir.path().join("deep/evil.txt").exists() && !dir.path().join("evil2.txt").exists());
    // An absolute name lands inside the target, like every other.
    assert_eq!(fs::read_to_string(out.join("abs.txt")).unwrap(), "x", "{r:?}");
}

/// Listing a compressed tar reads all of it, without a way to stop.
#[test]
fn listing_a_tar_can_be_cancelled() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.tar");
    make_tar(&a, &[("one.txt", "1"), ("two.txt", "2"), ("three.txt", "3")]);
    let asked = std::cell::Cell::new(0);
    let stop = || {
        asked.set(asked.get() + 1);
        asked.get() > 2
    };
    assert!(ArchiveIndex::open(&a, &stop).is_err());
    assert_eq!(asked.get(), 3, "asked before every entry, stopped at the third");
    assert_eq!(ArchiveIndex::open(&a, &|| false).unwrap().entries.len(), 3);
}

/// Links were left out without a word; a hard link is another name of a file of the archive.
#[test]
fn links_of_a_tar_are_listed_and_hard_links_extracted() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.tar");
    make_tar(&a, &[("data/file.txt", "content"), ("data/same.txt", "=> data/file.txt"), ("data/link", "-> file.txt")]);
    let index = ArchiveIndex::open(&a, &|| false).unwrap();
    let links: Vec<_> = index.entries.iter().filter_map(|e| e.link.clone()).collect();
    assert_eq!(links, [Link::Hard("data/file.txt".into()), Link::Symbolic("file.txt".into())]);

    // Without a platform no symbolic link can be made: that is an error of this entry, not of the archive.
    let out = dir.path().join("out");
    let r = extract(&a, &[], &out, false, &Control::new(), &PortableFiles).unwrap();
    assert_eq!(fs::read_to_string(out.join("data/same.txt")).unwrap(), "content");
    assert_eq!(r.errors.iter().map(|(path, _)| path.as_str()).collect::<Vec<_>>(), ["data/link"]);
    assert_eq!(r.files, 2);
}

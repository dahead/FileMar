use super::*;
use crate::control::Control;
use crate::file_ops::Progress;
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
    let index = ArchiveIndex::open(&a).unwrap();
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
    let result = extract(&a, &["docs/guide".into()], &out, false, &Control::new()).unwrap();
    assert_eq!(fs::read_to_string(out.join("guide/one.md")).unwrap(), "1", "{result:?}");
}

#[test]
fn extract_here_names_the_folder_without_the_double_ending() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("photos.tar.gz");
    make_tar_gz(&a);
    let (folder, _) = extract_here(&a, &Control::new(), &Progress::default()).unwrap();
    assert_eq!(folder, dir.path().join("photos"));
}

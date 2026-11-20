//! Searching folders for duplicates.

use super::*;
use crate::dir_reader::StdDirReader;
use crate::file_ops::{FileIdentity, PortableFiles};
use crate::listing::{ATTR_HIDDEN, ItemMeta};
use std::ffi::OsStr;
use std::path::Path;

fn write(path: &Path, data: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, data).unwrap();
}

/// Like the platform readers: names starting with a dot are hidden; names starting with "link" are names of one
/// file with several names.
struct Reader;

impl DirReader for Reader {
    fn read_dir(&self, dir: &Path, visit: &mut dyn FnMut(&OsStr, ItemMeta)) -> std::io::Result<()> {
        StdDirReader.read_dir(dir, &mut |name, mut meta| {
            let text = name.to_string_lossy();
            if text.starts_with('.') {
                meta.attrs |= ATTR_HIDDEN;
            }
            if text.starts_with("link") {
                meta.hard_link_id = 7;
            }
            visit(name, meta)
        })
    }
}

/// Paths named "link*" lead to one file.
struct Linked;

impl Files for Linked {
    fn identity(&self, path: &Path) -> Option<FileIdentity> {
        let name = path.file_name()?.to_string_lossy();
        name.starts_with("link").then_some((1, 1))
    }
}

fn search(files: &[PathBuf], folders: &[PathBuf], include_hidden: bool) -> CompareResult {
    let search = Search { files, folders, include_hidden };
    compare(&search, &Reader, &Linked, &Control::new(), &Progress::default())
}

fn names(r: &CompareResult) -> Vec<Vec<String>> {
    let name = |i: &u32| r.files[*i as usize].path.file_name().unwrap().to_string_lossy().into_owned();
    r.groups.iter().map(|g| g.files.iter().map(name).collect()).collect()
}

#[test]
fn a_folder_search_lists_only_the_duplicates_found_below() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    write(&d.join("a/one"), b"same");
    write(&d.join("a/b/two"), b"same");
    write(&d.join("a/b/c/three"), b"same");
    write(&d.join("a/lonely"), b"other");
    write(&d.join("a/b/samesize"), b"diff");
    let r = search(&[], &[d.join("a")], false);
    let mut groups = names(&r);
    groups[0].sort();
    assert_eq!(groups, [["one", "three", "two"]]);
    assert_eq!(r.files.len(), 3, "unique files are not listed");
    assert_eq!((r.compared, r.unique_count), (5, 2));
    assert!(r.unique.is_empty());
    assert_eq!(r.pairing, None);
}

#[test]
fn empty_and_hidden_files_are_left_out_unless_hidden_ones_are_shown() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    write(&d.join("x"), b"data");
    write(&d.join(".x"), b"data");
    write(&d.join("empty1"), b"");
    write(&d.join("empty2"), b"");
    write(&d.join(".hidden/y"), b"data");
    assert!(search(&[], &[d.to_path_buf()], false).groups.is_empty());
    assert_eq!(search(&[], &[d.to_path_buf()], true).duplicate_files(), 3);
}

#[test]
fn a_folder_inside_another_is_searched_once() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    write(&d.join("sub/f"), b"only one");
    let r = search(&[d.join("sub/f")], &[d.to_path_buf(), d.join("sub"), d.to_path_buf()], false);
    assert!(r.groups.is_empty(), "no file is its own duplicate");
    assert_eq!(r.compared, 1);
}

#[test]
fn given_files_and_folders_are_compared_together() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    write(&d.join("here"), b"content");
    write(&d.join("there/copy"), b"content");
    write(&d.join("there/copy2"), b"content");
    let r = search(&[d.join("here")], &[d.join("there")], false);
    assert_eq!(r.duplicate_files(), 3);
    assert_eq!(r.groups[0].size, 7);
    let modified = crate::dir_reader::meta_from_std(&std::fs::metadata(d.join("here")).unwrap()).modified;
    assert!(r.files.iter().all(|f| f.modified == modified && f.hash == Some(r.groups[0].hash)));
}

#[test]
fn names_of_one_file_count_once_and_stand_together() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    write(&d.join("link1"), b"linked");
    write(&d.join("link2"), b"linked");
    write(&d.join("copy"), b"linked");
    let r = search(&[], &[d.to_path_buf()], false);
    assert_eq!(r.compared, 3);
    assert_eq!(r.duplicate_files(), 3, "the other name stands with its file");
    // Two names of one file alone are no duplicates.
    std::fs::remove_file(d.join("copy")).unwrap();
    let r = search(&[], &[d.to_path_buf()], false);
    assert!(r.groups.is_empty());
    assert_eq!(r.unique_count, 2);
}

#[cfg(unix)]
#[test]
fn links_to_files_are_not_followed() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    write(&d.join("real"), b"target");
    std::os::unix::fs::symlink(d.join("real"), d.join("alias")).unwrap();
    let progress = Progress::default();
    let search = Search { files: &[], folders: &[d.to_path_buf()], include_hidden: false };
    let r = compare(&search, &crate::dir_reader::StdDirReader, &PortableFiles, &Control::new(), &progress);
    assert!(r.groups.is_empty());
    assert_eq!(r.compared, 1);
}

#[test]
fn an_unreadable_folder_is_an_error_not_a_failed_file() {
    let dir = tempfile::tempdir().unwrap();
    let r = search(&[], &[dir.path().join("missing")], false);
    assert_eq!((r.errors.len(), r.failed.len()), (1, 0));
}

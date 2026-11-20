use super::*;
use crate::file_ops::{FileIdentity, PortableFiles};
use std::path::Path;

fn write(dir: &Path, name: &str, data: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, data).unwrap();
    path
}

fn run(paths: &[PathBuf]) -> (CompareResult, crate::file_ops::ProgressSnapshot) {
    let progress = Progress::default();
    let result = compare_paths(paths, &PortableFiles, &Control::new(), &progress);
    (result, progress.snapshot())
}

/// Compares the given files (no folders).
fn compare_paths(paths: &[PathBuf], files: &dyn Files, control: &Control, progress: &Progress) -> CompareResult {
    let search = Search { files: paths, ..Default::default() };
    compare(&search, &crate::dir_reader::StdDirReader, files, control, progress)
}

/// Some bytes that differ from file to file.
fn data(seed: u8, len: usize) -> Vec<u8> {
    (0..len).map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed)).collect()
}

#[test]
fn two_equal_files_are_identical_and_hashed_in_the_same_pass() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = data(1, 3 << 20);
    let paths = [write(dir.path(), "a", &bytes), write(dir.path(), "b", &bytes)];
    let (r, progress) = run(&paths);
    assert_eq!(r.pairing, Some(Pairing::Identical));
    assert_eq!(r.groups.len(), 1);
    assert_eq!(r.groups[0].hash, *blake3::hash(&bytes).as_bytes());
    assert_eq!((progress.done_bytes, progress.total_bytes), (6 << 20, 6 << 20));
}

#[test]
fn two_files_tell_the_first_different_byte() {
    let dir = tempfile::tempdir().unwrap();
    let a = data(1, (2 << 20) + 100);
    let mut b = a.clone();
    b[(1 << 20) + 7] ^= 1;
    let paths = [write(dir.path(), "a", &a), write(dir.path(), "b", &b)];
    let (r, progress) = run(&paths);
    assert_eq!(r.pairing, Some(Pairing::DifferentAt((1 << 20) + 7)));
    assert_eq!(r.unique, [0, 1]);
    assert_eq!(progress.done_bytes, progress.total_bytes, "the bytes left unread count as done");
}

#[test]
fn files_of_different_sizes_are_never_read() {
    let dir = tempfile::tempdir().unwrap();
    let paths = [write(dir.path(), "a", b"abc"), write(dir.path(), "b", b"abcd")];
    let (r, progress) = run(&paths);
    assert_eq!(r.pairing, Some(Pairing::DifferentSizes));
    assert_eq!(progress.total_bytes, 0);
}

#[test]
fn many_files_form_duplicate_groups_largest_first() {
    let dir = tempfile::tempdir().unwrap();
    let big = data(2, 200 << 10);
    let mut big_other = big.clone();
    *big_other.last_mut().unwrap() ^= 1; // same start, different end
    let small = data(3, 1000);
    let paths = [
        write(dir.path(), "small1", &small),
        write(dir.path(), "big1", &big),
        write(dir.path(), "lonely", &data(4, 77)),
        write(dir.path(), "big2", &big),
        write(dir.path(), "big_other", &big_other),
        write(dir.path(), "small2", &small),
        write(dir.path(), "big3", &big),
        write(dir.path(), "small_other", &data(5, 1000)),
        write(dir.path(), "small3", &small),
    ];
    let (r, progress) = run(&paths);
    let groups: Vec<&[u32]> = r.groups.iter().map(|g| &g.files[..]).collect();
    assert_eq!(groups, [&[1, 3, 6][..], &[0, 5, 8][..]]);
    assert_eq!(r.unique, [2, 4, 7]);
    assert_eq!(r.groups[0].hash, *blake3::hash(&big).as_bytes());
    assert_eq!(r.files[1].hash, Some(r.groups[0].hash));
    assert_eq!(r.duplicate_files(), 6);
    assert_eq!((r.compared, r.unique_count), (9, 3));
    assert_eq!(r.pairing, None);
    assert_eq!(progress.done_bytes, progress.total_bytes);
}

#[test]
fn an_unreadable_file_fails_alone() {
    let dir = tempfile::tempdir().unwrap();
    let paths = [write(dir.path(), "a", b"x"), dir.path().join("missing"), write(dir.path(), "c", b"x")];
    let (r, _) = run(&paths);
    assert_eq!((r.failed.clone(), r.errors.len()), (vec![1], 1));
    assert_eq!(r.groups.len(), 1);
    assert_eq!(r.pairing, None);
}

#[test]
fn a_folder_is_no_file() {
    let dir = tempfile::tempdir().unwrap();
    let paths = [write(dir.path(), "a", b"x"), dir.path().to_path_buf()];
    let (r, _) = run(&paths);
    assert_eq!(r.failed, [1]);
}

/// Paths named "link*" lead to the same file.
struct Linked;

impl crate::file_ops::Files for Linked {
    fn identity(&self, path: &Path) -> Option<FileIdentity> {
        let name = path.file_name()?.to_string_lossy();
        Some(if name.starts_with("link") { (1, 1) } else { (1, name.len() as u128 + 100) })
    }
}

#[test]
fn hard_links_count_once() {
    let dir = tempfile::tempdir().unwrap();
    let paths = [write(dir.path(), "link1", b"same"), write(dir.path(), "link2", b"same")];
    let progress = Progress::default();
    let r = compare_paths(&paths, &Linked, &Control::new(), &progress);
    assert_eq!(r.pairing, Some(Pairing::Identical));
    assert_eq!(r.unique, [0, 1]);
    assert_eq!(progress.snapshot().total_bytes, 0, "one file is not read");
}

#[test]
fn cancelling_stops_the_work() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = data(1, 1000);
    let paths = [write(dir.path(), "a", &bytes), write(dir.path(), "b", &bytes)];
    let control = Control::new();
    control.cancel();
    let r = compare_paths(&paths, &PortableFiles, &control, &Progress::default());
    assert!(r.cancelled);
    assert_eq!(r.pairing, None);
}

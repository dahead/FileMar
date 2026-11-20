//! Replacing duplicates with hard links, and taking it back.

use super::*;
use crate::file_ops::{FileIdentity, Trash};
use crate::undo::tests::DirTrash;
use std::fs;
use std::sync::Arc;

/// Identities as the platforms give them (device and inode).
struct Unix;

impl Files for Unix {
    fn identity(&self, path: &Path) -> Option<FileIdentity> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let m = fs::metadata(path).ok()?;
            Some((m.dev(), m.ino() as u128))
        }
        #[cfg(not(unix))]
        {
            let _ = path;
            None
        }
    }
}

fn modified(path: &Path) -> i64 {
    crate::dir_reader::meta_from_std(&fs::metadata(path).unwrap()).modified
}

/// A folder with a kept file and a duplicate of it, and the pair as compared.
fn setup() -> (tempfile::TempDir, Arc<dyn Trash>, LinkPair) {
    let dir = tempfile::tempdir().unwrap();
    let (kept, duplicate) = (dir.path().join("kept.bin"), dir.path().join("dup.bin"));
    fs::write(&kept, b"same bytes").unwrap();
    fs::write(&duplicate, b"same bytes").unwrap();
    let pair = LinkPair { modified: [modified(&duplicate), modified(&kept)], size: 10, duplicate, kept };
    let trash = DirTrash::create(dir.path());
    (dir, trash, pair)
}

fn run(pairs: &[LinkPair], trash: &dyn Trash) -> (Vec<LinkPair>, Vec<OpError>) {
    link(pairs, &Unix, trash, &Control::new(), &Progress::default())
}

#[cfg(unix)]
#[test]
fn a_duplicate_becomes_a_name_of_the_kept_file_and_undo_brings_it_back() {
    let (dir, trash, pair) = setup();
    let (done, errors) = run(std::slice::from_ref(&pair), trash.as_ref());
    assert_eq!((done.len(), errors), (1, vec![]));
    assert_eq!(Unix.identity(&pair.duplicate), Unix.identity(&pair.kept));
    // Nothing is left beside the two names.
    let names: Vec<_> = fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names.len(), 3, "kept, dup and the trash folder: {names:?}");

    let entry = crate::undo::UndoEntry::Linked { pairs: done };
    let files: Arc<dyn Files> = Arc::new(Unix);
    let stores = || crate::undo::Stores { attrs: &crate::file_ops::attrs::NoAttributes, tags: &crate::tags::NoTags };
    let case = crate::paths::PathCase::Sensitive;
    let undone = crate::undo::undo(&entry, case, &trash, &files, stores(), None);
    assert!(undone.errors.is_empty(), "{:?}", undone.errors);
    assert_ne!(Unix.identity(&pair.duplicate), Unix.identity(&pair.kept), "the duplicate is a file of its own again");
    assert_eq!(fs::read(&pair.duplicate).unwrap(), b"same bytes");

    let redone = crate::undo::undo(&undone.redo.unwrap(), case, &trash, &files, stores(), None);
    assert!(redone.errors.is_empty(), "{:?}", redone.errors);
    assert_eq!(Unix.identity(&pair.duplicate), Unix.identity(&pair.kept));
    assert!(matches!(redone.redo, Some(crate::undo::UndoEntry::Linked { .. })));
}

#[test]
fn a_file_changed_since_the_comparison_is_left_alone() {
    let (_dir, trash, mut pair) = setup();
    pair.modified[0] -= 100;
    let (done, errors) = run(&[pair.clone()], trash.as_ref());
    assert!(done.is_empty());
    assert_eq!(errors.len(), 1);
    assert_eq!(fs::read(&pair.duplicate).unwrap(), b"same bytes");
}

#[cfg(unix)]
#[test]
fn a_name_of_the_kept_file_is_left_as_it_is() {
    let (_dir, trash, pair) = setup();
    fs::remove_file(&pair.duplicate).unwrap();
    fs::hard_link(&pair.kept, &pair.duplicate).unwrap();
    let pair = LinkPair { modified: [modified(&pair.duplicate), modified(&pair.kept)], ..pair };
    let (done, errors) = run(&[pair], trash.as_ref());
    assert_eq!((done.len(), errors.len()), (0, 0));
}

#[test]
fn without_a_trash_nothing_changes() {
    let (dir, _, pair) = setup();
    let (done, errors) = run(std::slice::from_ref(&pair), &crate::file_ops::NoTrash);
    assert!(done.is_empty());
    assert_eq!(errors.len(), 1);
    let names: Vec<_> = fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names.len(), 3, "no link is left behind: {names:?}");
}

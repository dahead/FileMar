use super::*;
use crate::file_ops::attrs::tests::FakeAttributes;
use crate::file_ops::attrs::{AttrState, Attributes, HIDDEN, NoAttributes, READONLY};
use crate::file_ops::{Files, NoTrash, PortableFiles, Trash};
use crate::folder_colors::{FolderColors, Rgb};
use crate::paths::PathCase;
use crate::tags::{MemoryTags, NoTags, TagStore};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

fn no_trash() -> Arc<dyn Trash> {
    Arc::new(NoTrash)
}

fn stores() -> Stores<'static> {
    Stores { attrs: &NoAttributes, tags: &NoTags }
}

fn files() -> Arc<dyn Files> {
    Arc::new(PortableFiles)
}

/// A trash in a folder: items are renamed into it and back (newest first per original path).
pub(crate) struct DirTrash {
    dir: PathBuf,
    items: Mutex<HashMap<PathBuf, Vec<PathBuf>>>,
    /// Calls of `restore` (each would list the whole trash).
    restores: AtomicUsize,
}

impl DirTrash {
    pub(crate) fn create(dir: &Path) -> Arc<dyn Trash> {
        Self::counted(dir)
    }

    fn counted(dir: &Path) -> Arc<DirTrash> {
        fs::create_dir(dir.join(".trash")).unwrap();
        Arc::new(DirTrash { dir: dir.join(".trash"), items: Mutex::new(HashMap::new()), restores: AtomicUsize::new(0) })
    }
}

impl Trash for DirTrash {
    fn trash(&self, paths: &[PathBuf]) -> Vec<(PathBuf, String)> {
        let mut errors = Vec::new();
        for p in paths {
            let place = self.dir.join(crate::ids::new_id());
            match fs::rename(p, &place) {
                Ok(()) => self.items.lock().unwrap().entry(p.clone()).or_default().push(place),
                Err(e) => errors.push((p.clone(), e.to_string())),
            }
        }
        errors
    }

    fn restore(&self, originals: &[PathBuf]) -> Vec<(PathBuf, String)> {
        self.restores.fetch_add(1, Ordering::Relaxed);
        let mut errors = Vec::new();
        for original in originals {
            let place = self.items.lock().unwrap().get_mut(original).and_then(Vec::pop);
            let result = place.ok_or(std::io::ErrorKind::NotFound.into()).and_then(|p| fs::rename(p, original));
            if let Err(e) = result {
                errors.push((original.clone(), e.to_string()));
            }
        }
        errors
    }
}

fn revert(entry: &UndoEntry, trash: &Arc<dyn Trash>, attrs: &dyn Attributes) -> Reverted {
    undo(entry, PathCase::Sensitive, trash, &files(), Stores { attrs, tags: &NoTags }, None)
}

/// Undo, then redo: the redo step brings back the state after the operation, and gives the undo step again.
fn undo_redo(entry: &UndoEntry, trash: &Arc<dyn Trash>, attrs: &dyn Attributes) -> (Reverted, Reverted) {
    let undone = revert(entry, trash, attrs);
    let redone = revert(undone.redo.as_ref().expect("a redo step"), trash, attrs);
    (undone, redone)
}

#[test]
fn stack_is_limited_and_a_new_change_drops_redo() {
    let mut s = UndoStack::default();
    for i in 0..60 {
        s.push(UndoEntry::Created { paths: vec![PathBuf::from(i.to_string())] });
    }
    s.push(UndoEntry::Created { paths: vec![] });
    assert_eq!(s.len(), MAX_UNDO);
    assert_eq!(s.pop(), Some(UndoEntry::Created { paths: vec![PathBuf::from("59")] }));
    s.push_redo(UndoEntry::Trashed { paths: vec!["59".into()] });
    s.push_redone(UndoEntry::Created { paths: vec!["x".into()] });
    assert!(s.can_redo(), "a redone step keeps the remaining redo steps");
    s.push(UndoEntry::Created { paths: vec!["y".into()] });
    assert!(!s.can_redo(), "a new change drops them");
}

#[test]
fn undo_rename_moves_colors_back() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    fs::create_dir(d.join("new")).unwrap();
    let mut colors = FolderColors::new(PathCase::Sensitive);
    colors.set(&d.join("new"), Some(Rgb(1, 2, 3)));
    let entry = UndoEntry::Rename { folder: d.to_path_buf(), pairs: vec![("old".into(), "new".into())] };
    assert!(undo(&entry, PathCase::Sensitive, &no_trash(), &files(), stores(), Some(&mut colors)).errors.is_empty());
    assert!(d.join("old").is_dir());
    assert_eq!(colors.get(&d.join("old")), Some(Rgb(1, 2, 3)));
}

#[test]
fn redo_rename_with_a_partial_failure() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    fs::write(d.join("b"), "B").unwrap();
    fs::write(d.join("y"), "Y").unwrap();
    fs::write(d.join("x"), "taken").unwrap();
    let pairs = vec![("a".into(), "b".into()), ("x".into(), "y".into())];
    let entry = UndoEntry::Rename { folder: d.to_path_buf(), pairs };
    let (undone, redone) = undo_redo(&entry, &no_trash(), &NoAttributes);
    assert_eq!(undone.errors.len(), 1, "y -> x fails: x is taken");
    assert_eq!(undone.redo, Some(UndoEntry::Rename { folder: d.to_path_buf(), pairs: vec![("b".into(), "a".into())] }));
    assert!(redone.errors.is_empty());
    assert_eq!(fs::read_to_string(d.join("b")).unwrap(), "B");
    assert_eq!(redone.redo, Some(UndoEntry::Rename { folder: d.to_path_buf(), pairs: vec![("a".into(), "b".into())] }));
}

#[test]
fn undo_and_redo_move() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    fs::create_dir(d.join("target")).unwrap();
    fs::write(d.join("target/a (2).txt"), "A").unwrap();
    fs::write(d.join("taken.txt"), "T").unwrap();
    fs::write(d.join("target/taken.txt"), "moved").unwrap();
    let entry = UndoEntry::Move {
        pairs: vec![
            (d.join("gone/a.txt"), d.join("target/a (2).txt")),
            (d.join("taken.txt"), d.join("target/taken.txt")),
        ],
    };
    let (undone, redone) = undo_redo(&entry, &no_trash(), &NoAttributes);
    assert_eq!(undone.errors.len(), 1, "never overwrites: {:?}", undone.errors);
    assert_eq!(fs::read_to_string(d.join("taken.txt")).unwrap(), "T");
    assert_eq!(undone.redo, Some(UndoEntry::Move { pairs: vec![(d.join("target/a (2).txt"), d.join("gone/a.txt"))] }));
    assert!(redone.errors.is_empty());
    assert_eq!(fs::read_to_string(d.join("target/a (2).txt")).unwrap(), "A", "redo moves it again");
    assert_eq!(redone.redo, Some(UndoEntry::Move { pairs: vec![(d.join("gone/a.txt"), d.join("target/a (2).txt"))] }));
}

#[test]
fn undo_and_redo_created_and_trashed() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let trash = DirTrash::create(d);
    fs::write(d.join("new.txt"), "N").unwrap();
    let entry = UndoEntry::Created { paths: vec![d.join("new.txt"), d.join("already gone")] };
    let (undone, redone) = undo_redo(&entry, &trash, &NoAttributes);
    assert_eq!(undone.redo, Some(UndoEntry::Trashed { paths: vec![d.join("new.txt")] }), "only what was trashed");
    assert!(redone.errors.is_empty());
    assert_eq!(fs::read_to_string(d.join("new.txt")).unwrap(), "N", "redo of the undo restores it");
    assert_eq!(redone.redo, Some(UndoEntry::Created { paths: vec![d.join("new.txt")] }));

    // Trashed: one restores, one is in the way.
    fs::write(d.join("a"), "A").unwrap();
    fs::write(d.join("b"), "B").unwrap();
    assert!(trash.trash(&[d.join("a"), d.join("b")]).is_empty());
    fs::write(d.join("b"), "new B").unwrap();
    let entry = UndoEntry::Trashed { paths: vec![d.join("a"), d.join("b")] };
    let (undone, redone) = undo_redo(&entry, &trash, &NoAttributes);
    assert_eq!(undone.errors.len(), 1);
    assert_eq!(undone.redo, Some(UndoEntry::Created { paths: vec![d.join("a")] }));
    assert!(!d.join("a").exists(), "redo moved it to the trash again");
    assert_eq!(redone.redo, Some(UndoEntry::Trashed { paths: vec![d.join("a")] }));
}

/// Undoing a move of many items to the trash asks the trash once (it lists all its items for each call).
#[test]
fn undo_of_trashed_items_restores_them_in_one_call() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let trash = DirTrash::counted(d);
    let paths: Vec<PathBuf> = (0..50).map(|i| d.join(format!("f{i}"))).collect();
    for p in &paths {
        fs::write(p, "x").unwrap();
    }
    assert!(trash.trash(&paths).is_empty());
    let entry = UndoEntry::Trashed { paths: paths.clone() };
    let as_trash: Arc<dyn Trash> = trash.clone();
    let undone = revert(&entry, &as_trash, &NoAttributes);
    assert!(undone.errors.is_empty(), "{:?}", undone.errors);
    assert!(paths.iter().all(|p| p.exists()));
    assert_eq!(trash.restores.load(Ordering::Relaxed), 1);
}

#[test]
fn undo_and_redo_a_batch() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    fs::create_dir_all(d.join("one")).unwrap();
    fs::create_dir_all(d.join("two")).unwrap();
    fs::write(d.join("one/b"), "1").unwrap();
    fs::write(d.join("two/d"), "2").unwrap();
    let entry = UndoEntry::Batch(vec![
        UndoEntry::Rename { folder: d.join("one"), pairs: vec![("a".into(), "b".into())] },
        UndoEntry::Rename { folder: d.join("two"), pairs: vec![("c".into(), "d".into())] },
    ]);
    let (undone, redone) = undo_redo(&entry, &no_trash(), &NoAttributes);
    assert!(undone.errors.is_empty() && redone.errors.is_empty());
    assert!(matches!(&undone.redo, Some(UndoEntry::Batch(e)) if e.len() == 2));
    assert_eq!(fs::read_to_string(d.join("one/b")).unwrap(), "1");
    assert_eq!(fs::read_to_string(d.join("two/d")).unwrap(), "2");
    // A batch where only one part can be undone becomes that part.
    fs::write(d.join("two/c"), "in the way").unwrap();
    let undone = revert(&entry, &no_trash(), &NoAttributes);
    assert_eq!(undone.errors.len(), 1);
    assert_eq!(undone.redo, Some(UndoEntry::Rename { folder: d.join("one"), pairs: vec![("b".into(), "a".into())] }));
}

#[test]
fn undo_and_redo_attributes() {
    let fake = FakeAttributes::default();
    let after = AttrState { flags: READONLY, modified: Some(99), ..Default::default() };
    fake.0.lock().unwrap().insert("a".into(), after);
    let restore = AttrChange { clear: READONLY, set: 0, modified: Some(10), ..Default::default() };
    let entry = UndoEntry::Attributes {
        previous: vec![("a".into(), restore), ("missing".into(), AttrChange { set: HIDDEN, ..Default::default() })],
    };
    let (undone, redone) = undo_redo(&entry, &no_trash(), &fake);
    assert_eq!(undone.errors.len(), 1);
    let again = AttrChange { set: READONLY, clear: 0, modified: Some(99), ..Default::default() };
    assert_eq!(undone.redo, Some(UndoEntry::Attributes { previous: vec![("a".into(), again)] }));
    assert_eq!(fake.read(Path::new("a")).unwrap(), after, "redo restores the state after the change");
    assert_eq!(redone.redo, Some(UndoEntry::Attributes { previous: vec![("a".into(), restore)] }));
}

#[test]
fn entries_from_outcomes() {
    let outcome = OpOutcome { created: vec![PathBuf::from("x")], ..Default::default() };
    assert_eq!(UndoEntry::from_outcome(OpKind::Copy, &outcome), Some(UndoEntry::Created { paths: vec!["x".into()] }));
    assert_eq!(UndoEntry::from_outcome(OpKind::Delete, &outcome), None);
    assert_eq!(UndoEntry::from_outcome(OpKind::Move, &outcome), None, "nothing moved");
}

#[test]
fn tags_go_back_and_the_inverse_tags_again() {
    let tags = MemoryTags::default();
    let (a, b) = (Path::new("/a"), Path::new("/b"));
    tags.write(a, Some("Red,Work")).unwrap();
    tags.write(b, Some("Red")).unwrap();
    let entry = UndoEntry::Tags { previous: vec![(a.into(), Some("Work".into())), (b.into(), None)] };
    let stores = Stores { attrs: &NoAttributes, tags: &tags };
    let r = undo(&entry, PathCase::Sensitive, &no_trash(), &files(), stores, None);
    assert!(r.errors.is_empty());
    assert_eq!(tags.read(a).unwrap().as_deref(), Some("Work"));
    assert_eq!(tags.read(b).unwrap(), None);
    let redo = r.redo.unwrap();
    undo(&redo, PathCase::Sensitive, &no_trash(), &files(), Stores { attrs: &NoAttributes, tags: &tags }, None);
    assert_eq!(tags.read(a).unwrap().as_deref(), Some("Red,Work"));
    assert_eq!(tags.read(b).unwrap().as_deref(), Some("Red"));
}

use super::*;
use std::fs;
use std::sync::Mutex;

fn ctx(resolution: Resolution) -> OpContext {
    OpContext {
        case: PathCase::Sensitive,
        trash: Arc::new(NoTrash),
        files: Arc::new(PortableFiles),
        conflicts: Arc::new(FixedDecision(resolution)),
    }
}

fn run_op(kind: OpKind, sources: &[PathBuf], target: Option<&Path>, ctx: &OpContext) -> OpOutcome {
    let request = OpRequest { kind, sources: sources.to_vec(), target: target.map(Path::to_path_buf) };
    let progress = Progress::default();
    let outcome = run(&request, ctx, &Control::new(), &progress);
    assert_eq!(progress.phase(), Phase::Done);
    outcome
}

fn read(p: &Path) -> String {
    fs::read_to_string(p).unwrap()
}

/// src/{a.txt, dir/{b.txt, sub/c.txt}}, dst/
fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let (src, dst) = (dir.path().join("src"), dir.path().join("dst"));
    fs::create_dir_all(src.join("dir/sub")).unwrap();
    fs::create_dir_all(&dst).unwrap();
    fs::write(src.join("a.txt"), "A").unwrap();
    fs::write(src.join("dir/b.txt"), "B").unwrap();
    fs::write(src.join("dir/sub/c.txt"), "C").unwrap();
    (dir, src, dst)
}

#[test]
fn copy_files_and_folders() {
    let (_d, src, dst) = setup();
    let old = filetime::FileTime::from_unix_time(1_600_000_000, 0);
    filetime::set_file_mtime(src.join("a.txt"), old).unwrap();
    let request =
        OpRequest { kind: OpKind::Copy, sources: vec![src.join("a.txt"), src.join("dir")], target: Some(dst.clone()) };
    let op = start(request, ctx(Resolution::Skip)).unwrap();
    let progress = op.progress.clone();
    let out = op.wait().outcome;
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert_eq!(out.created, [dst.join("a.txt"), dst.join("dir")]);
    assert_eq!(read(&dst.join("dir/sub/c.txt")), "C");
    assert_eq!(filetime::FileTime::from_last_modification_time(&fs::metadata(dst.join("a.txt")).unwrap()), old);
    let snap = progress.snapshot();
    assert_eq!((snap.done_bytes, snap.total_bytes), (3, 3));
    assert_eq!(snap.fraction(), 1.0);
    assert!(src.join("a.txt").exists(), "copy keeps the source");
}

#[test]
fn copy_into_same_folder_and_into_itself() {
    let (_d, src, _dst) = setup();
    let c = ctx(Resolution::Skip);
    let out = run_op(OpKind::Copy, &[src.join("a.txt"), src.join("a.txt")], Some(&src), &c);
    assert_eq!(out.created, [src.join("a - Copy.txt"), src.join("a - Copy (2).txt")]);
    let out = run_op(OpKind::Copy, &[src.join("dir")], Some(&src.join("dir/sub")), &c);
    assert_eq!(out.errors.len(), 1);
    assert!(out.created.is_empty());
    let out = run_op(OpKind::Copy, &[src.join("missing")], Some(&src), &c);
    assert_eq!(out.errors[0].message, "Not found");
}

#[test]
fn into_itself_is_found_by_the_paths() {
    let sources = [PathBuf::from("/a/b"), PathBuf::from("/a/Docs")];
    assert_eq!(into_itself(&sources, Path::new("/a/b"), PathCase::Sensitive), Some(Path::new("/a/b")));
    assert_eq!(into_itself(&sources, Path::new("/a/docs/x"), PathCase::Insensitive), Some(Path::new("/a/Docs")));
    assert_eq!(into_itself(&sources, Path::new("/a/docs/x"), PathCase::Sensitive), None);
    assert_eq!(into_itself(&sources, Path::new("/a"), PathCase::Sensitive), None);
    assert_eq!(into_itself(&sources, Path::new("/a/bc"), PathCase::Sensitive), None);
}

#[test]
fn move_renames_and_merges() {
    let (_d, src, dst) = setup();
    fs::create_dir_all(dst.join("dir")).unwrap();
    fs::write(dst.join("dir/existing.txt"), "E").unwrap();
    let out = run_op(OpKind::Move, &[src.join("a.txt"), src.join("dir")], Some(&dst), &ctx(Resolution::Skip));
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert!(!src.join("a.txt").exists() && !src.join("dir").exists(), "merged source folder is removed");
    assert_eq!(read(&dst.join("dir/existing.txt")), "E");
    assert_eq!(read(&dst.join("dir/sub/c.txt")), "C");
    assert!(out.moved.contains(&(src.join("a.txt"), dst.join("a.txt"))));
    assert!(out.moved.contains(&(src.join("dir/sub"), dst.join("dir/sub"))), "merge records the moved children");
    let out = run_op(OpKind::Move, &[dst.join("a.txt")], Some(&dst), &ctx(Resolution::Skip));
    assert!(out.moved.is_empty() && out.errors.is_empty(), "moving into the same folder does nothing");
}

#[test]
fn conflicts() {
    let (_d, src, dst) = setup();
    fs::write(dst.join("a.txt"), "old").unwrap();
    let out = run_op(OpKind::Copy, &[src.join("a.txt")], Some(&dst), &ctx(Resolution::Skip));
    assert_eq!(read(&dst.join("a.txt")), "old");
    assert!(out.created.is_empty());
    run_op(OpKind::Copy, &[src.join("a.txt")], Some(&dst), &ctx(Resolution::KeepBoth));
    assert_eq!(read(&dst.join("a (2).txt")), "A");
    let out = run_op(OpKind::Move, &[src.join("a.txt")], Some(&dst), &ctx(Resolution::Replace));
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert_eq!(read(&dst.join("a.txt")), "A");
    fs::write(dst.join("dir"), "a file named like the folder").unwrap();
    let out = run_op(OpKind::Copy, &[src.join("dir")], Some(&dst), &ctx(Resolution::Replace));
    assert_eq!(out.errors[0].message, "A file and a folder have the same name");
}

#[test]
fn conflict_dialog_through_a_channel() {
    let (_d, src, dst) = setup();
    fs::write(dst.join("a.txt"), "old").unwrap();
    fs::write(src.join("z.txt"), "Z").unwrap();
    fs::write(dst.join("z.txt"), "old").unwrap();
    let (handler, requests) = channel_handler();
    let ctx = OpContext { conflicts: handler, ..ctx(Resolution::Skip) };
    let request = OpRequest {
        kind: OpKind::Copy,
        sources: vec![src.join("a.txt"), src.join("z.txt")],
        target: Some(dst.clone()),
    };
    let op = start(request, ctx).unwrap();
    let first = requests.recv().unwrap();
    assert!(!first.conflict.same_size());
    assert_eq!(op.progress.phase(), Phase::Conflict);
    first.reply.send(Decision { resolution: Resolution::Replace, for_all: true }).unwrap();
    let out = op.wait().outcome;
    assert!(requests.try_recv().is_err(), "for_all answers the second conflict");
    assert_eq!(read(&dst.join("z.txt")), "Z");
    assert!(!out.cancelled);

    // Closing the dialog (dropping the reply) cancels.
    let (handler, requests) = channel_handler();
    let ctx = OpContext { conflicts: handler, ..self::ctx(Resolution::Skip) };
    let request =
        OpRequest { kind: OpKind::Copy, sources: vec![src.join("dir/b.txt")], target: Some(src.join("dir/sub")) };
    fs::write(src.join("dir/sub/b.txt"), "x").unwrap();
    let op = start(request, ctx).unwrap();
    drop(requests.recv().unwrap());
    assert!(op.wait().outcome.cancelled);
}

#[test]
fn delete_and_trash() {
    let (_d, src, _dst) = setup();
    let out = run_op(OpKind::Delete, &[src.join("dir")], None, &ctx(Resolution::Skip));
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert_eq!(out.deleted, [src.join("dir")]);
    assert!(!src.join("dir").exists());

    struct FakeTrash(Mutex<Vec<PathBuf>>);
    impl Trash for FakeTrash {
        fn trash(&self, paths: &[PathBuf]) -> Vec<(PathBuf, String)> {
            for p in paths {
                fs::remove_file(p).unwrap();
                self.0.lock().unwrap().push(p.clone());
            }
            Vec::new()
        }
        fn restore(&self, _originals: &[PathBuf]) -> Vec<(PathBuf, String)> {
            Vec::new()
        }
    }
    let trash = Arc::new(FakeTrash(Mutex::new(Vec::new())));
    let c = OpContext { trash: trash.clone(), ..ctx(Resolution::Skip) };
    let out = run_op(OpKind::Trash, &[src.join("a.txt")], None, &c);
    assert_eq!(out.trashed, [src.join("a.txt")]);
    assert_eq!(trash.0.lock().unwrap().len(), 1);
    let out = run_op(OpKind::Trash, &[src.join("nothing")], None, &ctx(Resolution::Skip));
    assert_eq!(out.errors[0].message, "No trash available");
}

/// A folder goes to the trash as one item with everything in it.
#[test]
fn trash_takes_folders_whole() {
    let (_d, src, _dst) = setup();
    struct FolderTrash(Mutex<Vec<PathBuf>>);
    impl Trash for FolderTrash {
        fn trash(&self, paths: &[PathBuf]) -> Vec<(PathBuf, String)> {
            for p in paths {
                fs::remove_dir_all(p).unwrap();
                self.0.lock().unwrap().push(p.clone());
            }
            Vec::new()
        }
        fn restore(&self, _originals: &[PathBuf]) -> Vec<(PathBuf, String)> {
            Vec::new()
        }
    }
    let trash = Arc::new(FolderTrash(Mutex::new(Vec::new())));
    let c = OpContext { trash: trash.clone(), ..ctx(Resolution::Skip) };
    let out = run_op(OpKind::Trash, &[src.join("dir")], None, &c);
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert_eq!(out.trashed, [src.join("dir")]);
    assert_eq!(*trash.0.lock().unwrap(), [src.join("dir")]);
    assert!(!src.join("dir").exists());
}

#[cfg(unix)]
#[test]
fn links_are_not_followed() {
    let (_d, src, dst) = setup();
    std::os::unix::fs::symlink(src.join("dir"), src.join("link")).unwrap();
    let out = run_op(OpKind::Copy, &[src.join("link")], Some(&dst), &ctx(Resolution::Skip));
    assert_eq!(out.errors[0].message, "Link (symlink/junction) – skipped", "without a platform");
    let out = run_op(OpKind::Delete, &[src.join("link")], None, &ctx(Resolution::Skip));
    assert!(out.errors.is_empty());
    assert!(!src.join("link").exists());
    assert!(src.join("dir/sub/c.txt").exists(), "the link target is untouched");
}

#[test]
fn content_comparison() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, c) = (dir.path().join("a"), dir.path().join("b"), dir.path().join("c"));
    fs::write(&a, "same").unwrap();
    fs::write(&b, "same").unwrap();
    fs::write(&c, "diff").unwrap();
    assert!(same_content(&a, &b, &Control::new()).unwrap());
    assert!(!same_content(&a, &c, &Control::new()).unwrap());
}

#[test]
fn copy_to_new_names() {
    let (_d, src, dst) = setup();
    fs::write(dst.join("taken.txt"), "old").unwrap();
    let pairs = vec![
        (src.join("a.txt"), src.join("a duplicate.txt")),
        (src.join("a.txt"), dst.join("taken.txt")),
        (src.join("dir"), dst.join("renamed dir")),
        (src.join("a.txt"), src.join("a.txt")),
        (src.join("dir"), src.join("dir/sub/inside")),
        (src.join("a.txt"), dst.join("missing/x.txt")),
    ];
    let progress = Progress::default();
    let out = copy_as(&pairs, &ctx(Resolution::KeepBoth), &Control::new(), &progress);
    assert_eq!(read(&src.join("a duplicate.txt")), "A");
    assert_eq!(read(&dst.join("taken (2).txt")), "A", "conflicts follow the policy");
    assert_eq!(read(&dst.join("renamed dir/sub/c.txt")), "C");
    assert_eq!(read(&src.join("a - Copy.txt")), "A", "the same path gets a free name");
    let created =
        [src.join("a duplicate.txt"), dst.join("taken (2).txt"), dst.join("renamed dir"), src.join("a - Copy.txt")];
    assert_eq!(out.created, created);
    assert_eq!(out.errors.len(), 2, "into itself, missing folder: {}", out.errors_text());
    assert_eq!(progress.snapshot().fraction(), 1.0);
}

/// Replacing writes the new file next to the old one first: a copy that is cancelled or fails leaves the old file.
#[test]
fn a_cancelled_replace_keeps_the_old_file() {
    let (_d, src, dst) = setup();
    fs::write(dst.join("a.txt"), "old").unwrap();
    /// Cancels the operation at the first chunk of a copy.
    struct CancelInTheMiddle(Control);
    impl Files for CancelInTheMiddle {
        fn copy_file(
            &self,
            src: &Path,
            dst: &Path,
            meta: &fs::Metadata,
            _keep_created: bool,
            tick: &mut Tick,
        ) -> Result<(), CopyError> {
            self.0.cancel();
            PortableFiles.copy_file(src, dst, meta, false, tick)
        }
    }
    let control = Control::new();
    let c = OpContext { files: Arc::new(CancelInTheMiddle(control.clone())), ..ctx(Resolution::Replace) };
    let request = OpRequest { kind: OpKind::Copy, sources: vec![src.join("a.txt")], target: Some(dst.clone()) };
    let out = run(&request, &c, &control, &Progress::default());
    assert!(out.cancelled && out.errors.is_empty(), "{}", out.errors_text());
    assert_eq!(read(&dst.join("a.txt")), "old");
    assert_eq!(fs::read_dir(&dst).unwrap().count(), 1, "no temporary file is left");

    /// Fails every copy.
    struct Broken;
    impl Files for Broken {
        fn copy_file(&self, _: &Path, _: &Path, _: &fs::Metadata, _: bool, _: &mut Tick) -> Result<(), CopyError> {
            Err(CopyError::Io(std::io::Error::other("read error")))
        }
    }
    let c = OpContext { files: Arc::new(Broken), ..ctx(Resolution::Replace) };
    let out = run_op(OpKind::Move, &[src.join("dir/b.txt")], Some(&dst), &c);
    assert!(out.errors.is_empty(), "a move on one volume renames: {}", out.errors_text());
    let out = run_op(OpKind::Copy, &[src.join("a.txt")], Some(&dst), &c);
    assert_eq!(out.errors.len(), 1);
    assert_eq!(read(&dst.join("a.txt")), "old");
}

/// The portable copy keeps the permissions (the platforms' own copies are tested in `filemar-platform`).
#[test]
fn the_portable_copy_keeps_the_read_only_flag() {
    let (_d, src, dst) = setup();
    let mut perms = fs::metadata(src.join("a.txt")).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(src.join("a.txt"), perms).unwrap();
    let out = run_op(OpKind::Copy, &[src.join("a.txt")], Some(&dst), &ctx(Resolution::Skip));
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert!(fs::metadata(dst.join("a.txt")).unwrap().permissions().readonly());
}

/// Undoing a move after "keep both" moves `x (2).txt` back to `x.txt`: straight to that name, so an unrelated
/// `x (2).txt` in the original folder is neither merged nor renamed.
#[test]
fn move_as_goes_straight_to_the_new_name() {
    let (_d, src, dst) = setup();
    fs::write(dst.join("a (2).txt"), "unrelated").unwrap();
    fs::rename(src.join("a.txt"), src.join("a (2).txt")).unwrap();
    let pairs = [(src.join("a (2).txt"), dst.join("a.txt")), (src.join("dir"), dst.join("folder"))];
    let out = move_as(&pairs, &ctx(Resolution::Skip), &Control::new(), &Progress::default());
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert_eq!(read(&dst.join("a.txt")), "A");
    assert_eq!(read(&dst.join("a (2).txt")), "unrelated");
    assert_eq!(read(&dst.join("folder/sub/c.txt")), "C");
    assert_eq!(out.moved, pairs);
}

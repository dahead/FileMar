//! File operations with the platform's own [`Files`](filemar_core::file_ops::Files), on every platform: one file
//! by two paths, read-only items, into itself through a link. What only Linux has is in `linux/files_tests.rs`.

use filemar_core::control::Control;
use filemar_core::file_ops::{
    FixedDecision, NoTrash, OpContext, OpKind, OpOutcome, OpRequest, Progress, Resolution, run,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub fn ctx(resolution: Resolution) -> OpContext {
    let platform = crate::current();
    OpContext {
        case: platform.path_case(),
        trash: Arc::new(NoTrash),
        files: platform.files(),
        conflicts: Arc::new(FixedDecision(resolution)),
        nodes: Arc::new(filemar_core::file_ops::nodes::NoNodes),
        names: platform.name_rules(),
    }
}

pub fn run_op(kind: OpKind, sources: &[PathBuf], target: Option<&Path>, resolution: Resolution) -> OpOutcome {
    let request = OpRequest { kind, sources: sources.to_vec(), target: target.map(Path::to_path_buf) };
    run(&request, &ctx(resolution), &Control::new(), &Progress::default())
}

/// `<temp>/src/a.txt` ("A") and an empty `<temp>/dst`.
pub fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let (src, dst) = (dir.path().join("src"), dir.path().join("dst"));
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&dst).unwrap();
    fs::write(src.join("a.txt"), "A").unwrap();
    (dir, src, dst)
}

fn set_readonly(path: &Path) {
    let mut perms = fs::metadata(path).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(path, perms).unwrap();
}

/// Review item 8: replacing a file by itself (here: its other hard link) emptied it.
#[test]
fn a_file_is_not_replaced_by_itself() {
    let (_d, src, dst) = setup();
    fs::hard_link(src.join("a.txt"), dst.join("a.txt")).unwrap();
    for kind in [OpKind::Copy, OpKind::Move] {
        let out = run_op(kind, &[src.join("a.txt")], Some(&dst), Resolution::Replace);
        assert_eq!(out.errors.len(), 1, "{kind:?}: {}", out.errors_text());
        assert_eq!(fs::read_to_string(src.join("a.txt")).unwrap(), "A", "{kind:?}");
        assert_eq!(fs::read_to_string(dst.join("a.txt")).unwrap(), "A", "{kind:?}");
    }
    let files = crate::current().files();
    assert_eq!(files.identity(&src.join("a.txt")), files.identity(&dst.join("a.txt")));
    assert_ne!(files.identity(&src), files.identity(&dst));
    assert_eq!(files.identity(&src.join("missing")), None);
}

#[test]
fn read_only_files_are_copied_replaced_and_deleted() {
    let (_d, src, dst) = setup();
    set_readonly(&src.join("a.txt"));
    let out = run_op(OpKind::Copy, &[src.join("a.txt")], Some(&dst), Resolution::Skip);
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert!(fs::metadata(dst.join("a.txt")).unwrap().permissions().readonly(), "the flag is copied");
    fs::write(src.join("b.txt"), "B").unwrap();
    fs::rename(dst.join("a.txt"), dst.join("b.txt")).unwrap();
    let out = run_op(OpKind::Copy, &[src.join("b.txt")], Some(&dst), Resolution::Replace);
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert_eq!(fs::read_to_string(dst.join("b.txt")).unwrap(), "B", "a read-only target is replaced");
    assert_eq!(fs::read_dir(&dst).unwrap().count(), 1, "no temporary file is left");
    set_readonly(&dst.join("b.txt"));
    let out = run_op(OpKind::Move, &[src.join("b.txt")], Some(&dst), Resolution::Replace);
    assert!(out.errors.is_empty() && !src.join("b.txt").exists(), "{}", out.errors_text());
    let out = run_op(OpKind::Delete, std::slice::from_ref(&src), None, Resolution::Skip);
    assert!(out.errors.is_empty() && !src.exists(), "{}", out.errors_text());
}

#[test]
fn folders_keep_their_time_and_content() {
    let (_d, src, dst) = setup();
    fs::create_dir(src.join("sub")).unwrap();
    fs::write(src.join("sub/b.txt"), "B").unwrap();
    let before = fs::metadata(&src).unwrap().modified().unwrap();
    let out = run_op(OpKind::Copy, std::slice::from_ref(&src), Some(&dst), Resolution::Skip);
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert_eq!(fs::read_to_string(dst.join("src/sub/b.txt")).unwrap(), "B");
    assert_eq!(fs::metadata(dst.join("src")).unwrap().modified().unwrap(), before);
}

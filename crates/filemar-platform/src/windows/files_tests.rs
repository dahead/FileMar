//! The copy engine on Windows (`CopyFileEx`, [`WindowsFiles`]): named streams, hidden and system files and their
//! replacement, progress and cancel, the creation time of a move's copy, long paths, links and junctions. What every
//! platform shares (read-only items, one file by two paths) is in the shared `files_tests.rs`.

use super::files::{WindowsFiles, set_attributes};
use crate::files_tests::{run_op, setup};
use filemar_core::file_ops::{CopyError, Files, OpKind, Resolution};
use std::fs::{self, FileTimes};
use std::os::windows::fs::{FileTimesExt, FileTypeExt, MetadataExt};
use std::path::Path;
use std::time::{Duration, SystemTime};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM};

const HIDDEN_SYSTEM: u32 = FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0;

fn attributes(path: &Path) -> u32 {
    fs::symlink_metadata(path).unwrap().file_attributes()
}

/// Whether this account may create symbolic links (Developer Mode or elevation).
fn symlinks_allowed(dir: &Path) -> bool {
    let probe = dir.join("symlink-probe");
    let allowed = std::os::windows::fs::symlink_file("nowhere", &probe).is_ok();
    let _ = fs::remove_file(probe);
    allowed
}

#[test]
fn named_streams_go_along() {
    let (_d, src, dst) = setup();
    fs::write(src.join("a.txt:meta"), "M").unwrap();
    let out = run_op(OpKind::Copy, &[src.join("a.txt")], Some(&dst), Resolution::Skip);
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert_eq!(fs::read_to_string(dst.join("a.txt")).unwrap(), "A");
    assert_eq!(fs::read_to_string(dst.join("a.txt:meta")).unwrap(), "M", "the named stream is copied");
}

/// A hidden or system target used to be opened with `CREATE_ALWAYS`, which Windows refuses for such files.
#[test]
fn hidden_and_system_files_are_copied_and_replaced() {
    let (_d, src, dst) = setup();
    fs::write(src.join("h.txt"), "H").unwrap();
    set_attributes(&src.join("h.txt"), HIDDEN_SYSTEM);
    let out = run_op(OpKind::Copy, &[src.join("h.txt")], Some(&dst), Resolution::Skip);
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert_eq!(attributes(&dst.join("h.txt")) & HIDDEN_SYSTEM, HIDDEN_SYSTEM, "the attributes are copied");

    // A hidden and system target is replaced by a plain file, and by a hidden one.
    fs::write(src.join("a.txt"), "new A").unwrap();
    fs::write(dst.join("a.txt"), "old").unwrap();
    set_attributes(&dst.join("a.txt"), HIDDEN_SYSTEM);
    // A hidden file cannot be written with `CREATE_ALWAYS` either: give the source new content plainly.
    set_attributes(&src.join("h.txt"), 0);
    fs::write(src.join("h.txt"), "new H").unwrap();
    set_attributes(&src.join("h.txt"), HIDDEN_SYSTEM);
    let out = run_op(OpKind::Copy, &[src.join("a.txt"), src.join("h.txt")], Some(&dst), Resolution::Replace);
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert_eq!(fs::read_to_string(dst.join("a.txt")).unwrap(), "new A");
    assert_eq!(attributes(&dst.join("a.txt")) & HIDDEN_SYSTEM, 0, "the replacement has the source's attributes");
    assert_eq!(fs::read_to_string(dst.join("h.txt")).unwrap(), "new H");
    assert_eq!(attributes(&dst.join("h.txt")) & HIDDEN_SYSTEM, HIDDEN_SYSTEM);
    assert_eq!(fs::read_dir(&dst).unwrap().count(), 2, "no temporary file is left");

    let out = run_op(OpKind::Delete, &[dst.join("a.txt"), dst.join("h.txt")], None, Resolution::Skip);
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert_eq!(fs::read_dir(&dst).unwrap().count(), 0);
}

#[test]
fn progress_adds_up_and_a_cancel_leaves_nothing() {
    let (_d, src, dst) = setup();
    let big = src.join("big.bin");
    let len = 48 * 1024 * 1024;
    fs::write(&big, vec![7u8; len]).unwrap();
    let meta = fs::metadata(&big).unwrap();

    let (mut total, mut calls) = (0u64, 0u32);
    let mut tick = |step: u64| {
        total += step;
        calls += 1;
        true
    };
    WindowsFiles.copy_file(&big, &dst.join("copy.bin"), &meta, false, &mut tick).unwrap();
    assert_eq!(total, len as u64, "every byte is reported once");
    assert!(calls > 2, "progress comes in chunks ({calls} calls)");
    assert_eq!(fs::metadata(dst.join("copy.bin")).unwrap().len(), len as u64);

    // Cancelled as soon as the first bytes arrived.
    let mut tick = |step: u64| step == 0;
    let result = WindowsFiles.copy_file(&big, &dst.join("cancelled.bin"), &meta, false, &mut tick);
    assert!(matches!(result, Err(CopyError::Cancelled)), "{:?}", result.err().map(|e| format!("{e:?}")));
    assert!(!dst.join("cancelled.bin").exists(), "a cancelled copy leaves no partial file");

    // A target in the way is not touched.
    fs::write(dst.join("in the way.bin"), "keep").unwrap();
    let result = WindowsFiles.copy_file(&big, &dst.join("in the way.bin"), &meta, false, &mut |_| true);
    assert!(matches!(result, Err(CopyError::Io(_))));
    assert_eq!(fs::read_to_string(dst.join("in the way.bin")).unwrap(), "keep");
}

/// A move across volumes is a copy plus a delete: the copy keeps the creation time (`keep_created`).
#[test]
fn a_copy_for_a_move_keeps_its_creation_time() {
    let (_d, src, dst) = setup();
    let file = src.join("a.txt");
    let created = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    let modified = created + Duration::from_secs(3600);
    let times = FileTimes::new().set_created(created).set_modified(modified);
    fs::File::options().write(true).open(&file).unwrap().set_times(times).unwrap();
    let meta = fs::metadata(&file).unwrap();
    WindowsFiles.copy_file(&file, &dst.join("moved.txt"), &meta, true, &mut |_| true).unwrap();
    let copy = fs::metadata(dst.join("moved.txt")).unwrap();
    assert_eq!(copy.created().unwrap(), created);
    assert_eq!(copy.modified().unwrap(), modified);
    WindowsFiles.copy_file(&file, &dst.join("copied.txt"), &meta, false, &mut |_| true).unwrap();
    assert_eq!(fs::metadata(dst.join("copied.txt")).unwrap().modified().unwrap(), modified);
}

/// Paths beyond 248 characters need the `\\?\` prefix for the kernel's file functions.
#[test]
fn long_paths_are_copied_moved_and_deleted() {
    let (_d, src, dst) = setup();
    let mut deep = src.clone();
    while deep.as_os_str().len() < 320 {
        deep.push("a folder with a long name for the path");
    }
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join("deep.txt"), "D").unwrap();
    set_attributes(&deep.join("deep.txt"), FILE_ATTRIBUTE_HIDDEN.0);
    let rel = deep.strip_prefix(&src).unwrap().join("deep.txt");

    let out = run_op(OpKind::Copy, std::slice::from_ref(&src), Some(&dst), Resolution::Skip);
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    let copy = dst.join("src").join(&rel);
    assert_eq!(fs::read_to_string(&copy).unwrap(), "D");
    assert_ne!(attributes(&copy) & FILE_ATTRIBUTE_HIDDEN.0, 0);
    let files = crate::current().files();
    assert!(files.identity(&copy).is_some());
    assert_ne!(files.identity(&copy), files.identity(&deep.join("deep.txt")));

    let moved_to = dst.join("moved");
    fs::create_dir(&moved_to).unwrap();
    let out = run_op(OpKind::Move, &[dst.join("src")], Some(&moved_to), Resolution::Skip);
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert_eq!(fs::read_to_string(moved_to.join("src").join(&rel)).unwrap(), "D");

    let out = run_op(OpKind::Delete, &[moved_to.join("src"), src.clone()], None, Resolution::Skip);
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert!(!src.exists() && !moved_to.join("src").exists());
}

/// Links are copied as links, a junction as a folder link (which, like every symbolic link, needs Developer Mode or
/// elevation); without that right the copy names the reason instead of copying what the link leads to.
#[test]
fn links_and_junctions_are_copied_as_links() {
    let (_d, src, dst) = setup();
    let target = src.parent().unwrap().join("target");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("inside.txt"), "I").unwrap();
    junction(&target, &src.join("junction"));
    let allowed = symlinks_allowed(&src);
    if allowed {
        std::os::windows::fs::symlink_file("a.txt", src.join("to file")).unwrap();
        std::os::windows::fs::symlink_file("nowhere", src.join("broken")).unwrap();
        std::os::windows::fs::symlink_dir(&target, src.join("to folder")).unwrap();
    }
    let out = run_op(OpKind::Copy, std::slice::from_ref(&src), Some(&dst), Resolution::Skip);
    let copy = dst.join("src");
    assert_eq!(fs::read_to_string(copy.join("a.txt")).unwrap(), "A");
    if !allowed {
        assert_eq!(out.errors.len(), 1, "{}", out.errors_text());
        assert_eq!(out.errors[0].path, src.join("junction"));
        assert!(out.errors[0].message.contains("Developer Mode"), "{}", out.errors[0].message);
        assert!(!copy.join("junction").exists(), "the junction's target is not copied instead");
        eprintln!("symbolic links are not allowed for this account: only the refusal was checked");
        return;
    }
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    let kind = |name: &str| fs::symlink_metadata(copy.join(name)).unwrap().file_type();
    assert!(kind("junction").is_symlink_dir(), "a junction becomes a folder link");
    let files = crate::current().files();
    let inside = files.identity(&target.join("inside.txt"));
    assert!(inside.is_some());
    assert_eq!(files.identity(&copy.join("junction/inside.txt")), inside, "the link leads to the same folder");
    assert_eq!(files.identity(&copy.join("to folder/inside.txt")), inside);
    assert!(kind("to folder").is_symlink_dir());
    assert!(kind("to file").is_symlink_file() && kind("broken").is_symlink_file());
    assert_eq!(fs::read_link(copy.join("to file")).unwrap(), Path::new("a.txt"));
    assert_eq!(fs::read_link(copy.join("broken")).unwrap(), Path::new("nowhere"));
    assert_eq!(fs::read_to_string(target.join("inside.txt")).unwrap(), "I");
    let out = run_op(OpKind::Delete, std::slice::from_ref(&copy), None, Resolution::Skip);
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert!(target.join("inside.txt").exists(), "deleting the links leaves their targets");
}

/// The links of an archive: a folder link when the target exists as a folder, else a file link.
#[test]
fn archive_links_know_folders() {
    let (_d, src, _dst) = setup();
    fs::create_dir(src.join("sub")).unwrap();
    let result = WindowsFiles.make_link(Path::new("sub"), &src.join("to sub"));
    if !symlinks_allowed(&src) {
        let message = result.unwrap_err().to_string();
        assert!(message.contains("Developer Mode"), "{message}");
        eprintln!("symbolic links are not allowed for this account: only the refusal was checked");
        return;
    }
    result.unwrap();
    WindowsFiles.make_link(Path::new("a.txt"), &src.join("to a")).unwrap();
    WindowsFiles.make_link(Path::new("missing"), &src.join("to missing")).unwrap();
    let kind = |name: &str| fs::symlink_metadata(src.join(name)).unwrap().file_type();
    assert!(kind("to sub").is_symlink_dir());
    assert!(kind("to a").is_symlink_file() && kind("to missing").is_symlink_file());
    assert_eq!(fs::read_to_string(src.join("to a")).unwrap(), "A");
}

/// A junction made the way `mklink /J` does (no special right needed).
fn junction(target: &Path, link: &Path) {
    let status = std::process::Command::new("cmd.exe")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success(), "mklink /J failed");
    assert!(fs::symlink_metadata(link).unwrap().file_type().is_symlink_dir());
}

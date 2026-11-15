//! The copy engine on Linux, one test per defect of the review: pipes, permissions, links, extended attributes,
//! into itself through a link.

use crate::files_tests::{run_op, setup};
use filemar_core::file_ops::{OpKind, Resolution};
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::Path;

fn mode(path: &Path) -> u32 {
    fs::symlink_metadata(path).unwrap().mode() & 0o7777
}

fn chmod(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

/// Review item 2: opening a pipe blocked the operation for good.
#[test]
fn a_named_pipe_is_skipped_with_a_message() {
    let (_d, src, dst) = setup();
    rustix::fs::mkfifoat(rustix::fs::CWD, src.join("pipe"), rustix::fs::Mode::from_raw_mode(0o644)).unwrap();
    let out = run_op(OpKind::Copy, std::slice::from_ref(&src), Some(&dst), Resolution::Skip);
    assert_eq!(out.errors.len(), 1, "{}", out.errors_text());
    assert_eq!(out.errors[0].path, src.join("pipe"));
    assert!(dst.join("src/a.txt").exists() && !dst.join("src/pipe").exists());
}

/// Review item 9: 755 became 644, a folder 700 became 755, a key 600 became 644.
#[test]
fn permissions_are_kept() {
    let (_d, src, dst) = setup();
    for (name, bits) in [("script", 0o755), ("key", 0o600), ("read-only", 0o444)] {
        fs::write(src.join(name), "x").unwrap();
        chmod(&src.join(name), bits);
    }
    fs::create_dir(src.join("private")).unwrap();
    fs::write(src.join("private/inner"), "x").unwrap();
    chmod(&src.join("private"), 0o700);
    chmod(&src.join("private/inner"), 0o640);
    let out = run_op(OpKind::Copy, std::slice::from_ref(&src), Some(&dst), Resolution::Skip);
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    let copy = dst.join("src");
    let modes = ["script", "key", "read-only", "private", "private/inner"].map(|name| mode(&copy.join(name)));
    assert_eq!(modes, [0o755, 0o600, 0o444, 0o700, 0o640]);
    assert_eq!(mode(&copy), mode(&src));
}

/// Review of 2026-11-12: set-id bits and the owner stayed behind. The copy keeps the group (the user's own) and,
/// with that owner and group, the set-user-id / set-group-id bits of a file and the set-group-id bit of a folder.
#[test]
fn set_id_bits_and_the_group_travel_with_their_owner() {
    let (_d, src, dst) = setup();
    fs::write(src.join("tool"), "x").unwrap();
    chmod(&src.join("tool"), 0o6755);
    fs::create_dir(src.join("shared")).unwrap();
    chmod(&src.join("shared"), 0o2775);
    if mode(&src.join("tool")) != 0o6755 || mode(&src.join("shared")) & 0o2000 == 0 {
        return; // a file system that refuses set-id bits
    }
    let out = run_op(OpKind::Copy, std::slice::from_ref(&src), Some(&dst), Resolution::Skip);
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    let copy = dst.join("src");
    assert_eq!(mode(&copy.join("tool")), 0o6755);
    assert_eq!(mode(&copy.join("shared")), 0o2775);
    let (from, to) = (fs::metadata(src.join("tool")).unwrap(), fs::metadata(copy.join("tool")).unwrap());
    assert_eq!((to.uid(), to.gid()), (from.uid(), from.gid()));
}

/// Review item 10: a replaced read-only file became writable for everyone, and so did every deleted one (also
/// under its other names).
#[test]
fn replacing_and_deleting_widen_no_permissions() {
    let (_d, src, dst) = setup();
    chmod(&src.join("a.txt"), 0o444);
    fs::write(dst.join("a.txt"), "old").unwrap();
    chmod(&dst.join("a.txt"), 0o444);
    fs::hard_link(dst.join("a.txt"), dst.join("other name")).unwrap();
    let out = run_op(OpKind::Copy, &[src.join("a.txt")], Some(&dst), Resolution::Replace);
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert_eq!(fs::read_to_string(dst.join("a.txt")).unwrap(), "A");
    assert_eq!(mode(&dst.join("a.txt")), 0o444);
    assert_eq!(fs::read_to_string(dst.join("other name")).unwrap(), "old", "the other name keeps the old file");
    assert_eq!(mode(&dst.join("other name")), 0o444);
    let out = run_op(OpKind::Delete, &[dst.join("a.txt")], None, Resolution::Skip);
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert_eq!(mode(&dst.join("other name")), 0o444);
}

#[test]
fn a_read_only_folder_is_copied_and_deleted() {
    let (_d, src, dst) = setup();
    chmod(&src, 0o555);
    let out = run_op(OpKind::Copy, std::slice::from_ref(&src), Some(&dst), Resolution::Skip);
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert_eq!(mode(&dst.join("src")), 0o555);
    let out = run_op(OpKind::Delete, &[dst.join("src")], None, Resolution::Skip);
    assert!(out.errors.is_empty() && !dst.join("src").exists(), "{}", out.errors_text());
    chmod(&src, 0o755);
}

/// Review item 11: links to files were copied as regular files, broken links not at all.
#[test]
fn links_are_copied_as_links() {
    let (_d, src, dst) = setup();
    symlink("a.txt", src.join("to file")).unwrap();
    symlink("nowhere", src.join("broken")).unwrap();
    symlink(&dst, src.join("to folder")).unwrap();
    let out = run_op(OpKind::Copy, std::slice::from_ref(&src), Some(&dst), Resolution::Skip);
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    let copy = dst.join("src");
    assert_eq!(fs::read_link(copy.join("to file")).unwrap(), Path::new("a.txt"));
    assert_eq!(fs::read_link(copy.join("broken")).unwrap(), Path::new("nowhere"));
    assert_eq!(fs::read_link(copy.join("to folder")).unwrap(), dst);
    assert!(!copy.join("src").exists(), "the linked folder was not entered");
    // A link replaces a file without writing through it, and a file replaces a link without touching its target.
    fs::write(dst.join("to file"), "plain").unwrap();
    let out = run_op(OpKind::Copy, &[src.join("to file")], Some(&dst), Resolution::Replace);
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert_eq!(fs::read_link(dst.join("to file")).unwrap(), Path::new("a.txt"));
    symlink(src.join("a.txt"), dst.join("b.txt")).unwrap();
    fs::write(src.join("b.txt"), "B").unwrap();
    let out = run_op(OpKind::Copy, &[src.join("b.txt")], Some(&dst), Resolution::Replace);
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert!(!fs::symlink_metadata(dst.join("b.txt")).unwrap().file_type().is_symlink());
    assert_eq!(fs::read_to_string(src.join("a.txt")).unwrap(), "A", "the old link's target is untouched");
}

/// Review item 8, by a link: the target name is a link to the source.
#[test]
fn a_file_is_not_replaced_through_a_link_to_itself() {
    let (_d, src, dst) = setup();
    symlink(src.join("a.txt"), dst.join("a.txt")).unwrap();
    let out = run_op(OpKind::Copy, &[src.join("a.txt")], Some(&dst), Resolution::Replace);
    assert_eq!(out.errors.len(), 1, "{}", out.errors_text());
    assert_eq!(fs::read_to_string(src.join("a.txt")).unwrap(), "A");
}

/// "A folder can be copied into itself through a link": the check was by the path's text only.
#[test]
fn a_folder_is_not_copied_into_itself_through_a_link() {
    let (d, src, _dst) = setup();
    fs::create_dir(src.join("sub")).unwrap();
    symlink(src.join("sub"), d.path().join("door")).unwrap();
    for kind in [OpKind::Copy, OpKind::Move] {
        let out = run_op(kind, std::slice::from_ref(&src), Some(&d.path().join("door")), Resolution::Skip);
        assert_eq!(out.errors.len(), 1, "{kind:?}: {}", out.errors_text());
        assert_eq!(fs::read_dir(src.join("sub")).unwrap().count(), 0, "{kind:?}");
    }
    // The source's own folder reached through a link is still the same folder: a copy gets a new name.
    symlink(&src, d.path().join("alias")).unwrap();
    let out = run_op(OpKind::Copy, &[src.join("a.txt")], Some(&d.path().join("alias")), Resolution::Replace);
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert_eq!(fs::read_to_string(src.join("a.txt")).unwrap(), "A");
    assert_eq!(fs::read_to_string(src.join("a - Copy.txt")).unwrap(), "A");
}

/// "Copies drop extended attributes": tags, comments and the download origin live there.
#[test]
fn extended_attributes_travel_with_files_and_folders() {
    let (_d, src, dst) = setup();
    let set = |path: &Path| rustix::fs::setxattr(path, "user.filemar.test", b"tag", rustix::fs::XattrFlags::empty());
    if set(&src.join("a.txt")).is_err() || set(&src).is_err() {
        return eprintln!("skipped: the temporary folder's file system has no user attributes");
    }
    let out = run_op(OpKind::Copy, std::slice::from_ref(&src), Some(&dst), Resolution::Skip);
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    for path in [dst.join("src"), dst.join("src/a.txt")] {
        let mut value = [0u8; 8];
        let len = rustix::fs::getxattr(&path, "user.filemar.test", &mut value[..]).unwrap();
        assert_eq!(&value[..len], b"tag", "{}", path.display());
    }
}

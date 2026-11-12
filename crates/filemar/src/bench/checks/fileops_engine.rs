//! Third part of the `fileops` self-test ([`super::fileops`]): what the copy engine must never do. A file is not
//! replaced by itself, a cancelled replace keeps the old file, permission bits and links are copied as they are,
//! and a folder is not copied into itself through a link. Links and permission bits are tried where the system
//! lets the test make them.

use super::super::check::{StepFn, act};
use super::fileops::{State, conflict, decide, errors, finished, start, task, task_mut};
use super::fileops_more::until_some_bytes;
use super::fs_util;
use filemar_core::file_ops::{OpKind, Resolution};
use std::fs;

/// Permission bits no default gives a new file.
const MODE: u32 = 0o750;

pub fn steps() -> Vec<StepFn<State>> {
    vec![
        // A file and its hard link: "replace" must not empty it.
        act(|s: &mut State, e| {
            let folder = s.root.join("engine");
            let _ = fs::create_dir_all(&folder);
            let linked = fs::hard_link(s.single(), folder.join("file 3.bin")).is_ok();
            s.numbers.0 = u64::from(linked);
            if linked {
                let one = s.single();
                start(s, e, OpKind::Copy, vec![one], Some(&folder));
            } else {
                e.note("hard link not created: the same-file case is skipped");
            }
        }),
        finished(),
        act(|s: &mut State, e| {
            if s.numbers.0 == 1 {
                let (count, text) = errors(e, s.task);
                let source = fs::read(s.single()).unwrap_or_default();
                let intact = fs::read(s.root.join("engine").join("file 3.bin")).is_ok_and(|b| b == source);
                e.check(
                    "A file is not replaced by itself (hard link): an error, the content stays",
                    count == 1 && intact,
                    text,
                );
            }
            // A cancelled replace keeps the old file.
            let folder = s.root.join("engine");
            let _ = fs::write(folder.join("big.bin"), "old");
            let big = s.big.join("big.bin");
            start(s, e, OpKind::Copy, vec![big], Some(&folder));
        }),
        conflict(),
        act(|s: &mut State, e| {
            decide(s, e, Resolution::Replace, false);
            until_some_bytes(s, e);
            if let Some(t) = task_mut(e, s.task) {
                t.cancel();
            }
        }),
        finished(),
        act(|s: &mut State, e| {
            let folder = s.root.join("engine");
            let cancelled = task(e, s.task).and_then(|t| t.outcome.as_ref()).is_some_and(|o| o.cancelled);
            if cancelled {
                let old = fs::read(folder.join("big.bin")).is_ok_and(|b| b == b"old");
                let names = fs_util::names(&folder);
                let clean = !names.iter().any(|n| n.starts_with(".filemar-"));
                e.check(
                    "Cancel while replacing: the old file stays, no temporary file",
                    old && clean,
                    names.join(", "),
                );
            } else {
                e.note("the large file was copied before the cancel arrived: cancelled replace not checked");
            }
            // Permission bits and links are copied as they are.
            let platform = e.shared().platform;
            let tree = s.root.join("engine-source");
            let _ = fs::create_dir_all(tree.join("sub"));
            let _ = fs::write(tree.join("script.sh"), "#!/bin/sh\n");
            let has_mode = platform.set_permissions(&tree.join("script.sh"), MODE).is_ok();
            let has_link = platform.create_symlink(&tree.join("script.sh"), &tree.join("link")).is_ok();
            s.numbers = (u64::from(has_mode), u64::from(has_link));
            start(s, e, OpKind::Copy, vec![tree], Some(&folder));
        }),
        finished(),
        act(|s: &mut State, e| {
            let platform = e.shared().platform;
            let copy = s.root.join("engine").join("engine-source");
            let (count, text) = errors(e, s.task);
            e.check("Copy with a link and permission bits: no error", count == 0 && copy.join("sub").is_dir(), text);
            if s.numbers.0 == 1 {
                let mode = platform.file_details(&copy.join("script.sh")).mode.map(|m| m & 0o777);
                e.check("Copy keeps the permission bits", mode == Some(MODE), format!("{mode:?}"));
            } else {
                e.note("no permission bits on this system: not checked");
            }
            if s.numbers.1 == 1 {
                let link = fs::symlink_metadata(copy.join("link")).is_ok_and(|m| m.file_type().is_symlink());
                e.check("A link is copied as a link", link, "");
            } else {
                e.note("symbolic link not created (Windows: Developer Mode or elevation): not checked");
            }
            // Into itself through a link.
            let (tree, door) = (s.root.join("engine-source"), s.root.join("door"));
            s.task = 0;
            if platform.create_symlink(&tree.join("sub"), &door).is_ok() {
                start(s, e, OpKind::Copy, vec![tree], Some(&door));
            }
        }),
        finished(),
        act(|s: &mut State, e| {
            if s.task != 0 {
                let (count, text) = errors(e, s.task);
                let empty = fs_util::names(&s.root.join("engine-source").join("sub")).is_empty();
                e.check(
                    "Copy a folder into itself through a link: an error, nothing copied",
                    count == 1 && empty,
                    text,
                );
            }
        }),
    ]
}

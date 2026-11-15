//! Second half of the `fileops` self-test ([`super::fileops`]): pause and resume in the middle of a large file,
//! cancel, an unreadable file, move (rename) and merge, delete permanently, trash and restore.

use super::super::check::{Env, Flow, StepFn, act, sleep, step};
use super::fileops::{OP_LIMIT, State, decide, errors, finished, start, task, task_mut};
use super::fs_util::{self, digest};
use filemar_core::file_ops::{OpKind, Resolution};
use std::fs;
use std::time::{Duration, Instant};

/// Bytes copied before the large file is paused or cancelled.
const SOME_BYTES: u64 = 20 << 20;

/// Waits (blocking, at most 5 s) until the current operation has copied [`SOME_BYTES`]: on a fast disk the large
/// file is copied within a frame or two, so the step watches it closely.
pub fn until_some_bytes(s: &State, e: &Env) {
    let Some(t) = task(e, s.task) else { return };
    let until = Instant::now() + Duration::from_secs(5);
    while t.progress_now().done_bytes < SOME_BYTES && t.outcome.is_none() && Instant::now() < until {
        std::thread::sleep(Duration::from_micros(200));
    }
}

fn done_bytes(s: &State, e: &Env) -> u64 {
    task(e, s.task).map_or(0, |t| t.progress_now().done_bytes)
}

pub fn steps() -> Vec<StepFn<State>> {
    vec![
        // 7. Pause in the middle of the large file, resume.
        act(|s: &mut State, e| {
            let target = s.root.join("target-big");
            let _ = fs::create_dir_all(&target);
            let big = s.big.join("big.bin");
            start(s, e, OpKind::Copy, vec![big], Some(&target));
            until_some_bytes(s, e);
            if let Some(t) = task_mut(e, s.task) {
                t.toggle_pause();
            }
        }),
        sleep(Duration::from_millis(300)),
        act(|s: &mut State, e| s.numbers.0 = done_bytes(s, e)),
        sleep(Duration::from_millis(700)),
        act(|s: &mut State, e| {
            s.numbers.1 = done_bytes(s, e);
            let (p1, p2) = s.numbers;
            let running = task(e, s.task).is_some_and(|t| t.outcome.is_none() && t.is_paused());
            let ok = running && p1 == p2 && p1 < 200 << 20;
            e.check("Pause stops in the middle of the file", ok, format!("{} MB / {} MB", p1 >> 20, p2 >> 20));
            if let Some(t) = task_mut(e, s.task) {
                t.toggle_pause();
            }
        }),
        finished(),
        act(|s: &mut State, e| {
            let same = digest(&s.big) == digest(&s.root.join("target-big"));
            let (count, text) = errors(e, s.task);
            e.check("Resume: the large file is complete and identical", same && count == 0, text);
            // 8. Cancel: the partly copied file is removed.
            let target = s.root.join("target-big");
            let _ = fs::remove_file(target.join("big.bin"));
            let big = s.big.join("big.bin");
            start(s, e, OpKind::Copy, vec![big], Some(&target));
            until_some_bytes(s, e);
            if let Some(t) = task_mut(e, s.task) {
                t.cancel();
            }
        }),
        finished(),
        act(|s: &mut State, e| {
            let cancelled = task(e, s.task).and_then(|t| t.outcome.as_ref()).is_some_and(|o| o.cancelled);
            let gone = !s.root.join("target-big").join("big.bin").exists();
            e.check("Cancel: state cancelled, the partly copied file removed", cancelled && gone, "");
            // 9. A target folder that cannot be written: one error, the rest is copied.
            let locked = s.root.join("locked");
            let _ = fs::create_dir_all(locked.join("sub"));
            let _ = fs::write(locked.join("a.txt"), "a");
            let _ = fs::write(locked.join("sub").join("c.txt"), "c");
            let blocked = s.dst.join("locked").join("sub");
            let _ = fs::create_dir_all(&blocked);
            if !make_unwritable(&blocked) {
                s.task = 0;
                return e.note("write-protected folder skipped (it stays writable here, e.g. Windows or root)");
            }
            let dst = s.dst.clone();
            start(s, e, OpKind::Copy, vec![locked], Some(&dst));
        }),
        finished(),
        act(|s: &mut State, e| {
            if s.task != 0 {
                let (count, text) = errors(e, s.task);
                let copied = s.dst.join("locked").join("a.txt").exists();
                fs_util::set_readonly(&s.dst.join("locked").join("sub"), false);
                e.check("Write-protected target folder: 1 error, the other file copied", count == 1 && copied, text);
            }
            // 10. Move (a rename on the same drive).
            let (from, to) = (s.root.join("move"), s.root.join("moved"));
            let _ = fs_util::copy_tree(&s.src, &from);
            let _ = fs::create_dir_all(&to);
            start(s, e, OpKind::Move, vec![from], Some(&to));
        }),
        finished(),
        act(|s: &mut State, e| {
            let (from, to) = (s.root.join("move"), s.root.join("moved"));
            let ms = task(e, s.task).map_or(0, |t| t.started.elapsed().as_millis());
            let moved = task(e, s.task).and_then(|t| t.outcome.as_ref()).map_or(0, |o| o.moved.len());
            let same = digest(&to.join("move")) == s.src_digest;
            let (_, text) = errors(e, s.task);
            e.check(&format!("Move (rename) within {ms} ms"), !from.exists() && same && moved == 1, text);
            // 11. Move into the existing folder: merge.
            let _ = fs_util::copy_tree(&s.src, &from);
            let _ = fs::remove_file(from.join("Folder 2").join("Subfolder café ü2").join("file 5.bin"));
            let _ = fs::write(from.join("new.txt"), "new");
            start(s, e, OpKind::Move, vec![from], Some(&to));
        }),
        step(|s: &mut State, e| {
            let asks = task(e, s.task).is_none_or(|t| t.conflict.is_some() || t.is_finished());
            if e.wait_while(!asks, OP_LIMIT) { Flow::Wait } else { Flow::Next }
        }),
        act(|s: &mut State, e| decide(s, e, Resolution::Replace, true)),
        finished(),
        act(|s: &mut State, e| {
            let (from, to) = (s.root.join("move"), s.root.join("moved").join("move"));
            let merged = to.join("new.txt").exists()
                && to.join("Folder 2").join("Subfolder café ü2").join("file 5.bin").exists();
            let (count, text) = errors(e, s.task);
            e.check(
                "Move into an existing folder: merged, the empty source removed",
                !from.exists() && merged && count == 0,
                text,
            );
            // 12. Delete permanently (also read-only files).
            let doomed = s.root.join("delete");
            let _ = fs_util::copy_tree(&s.src, &doomed);
            start(s, e, OpKind::Delete, vec![doomed], None);
        }),
        finished(),
        act(|s: &mut State, e| {
            let (count, text) = errors(e, s.task);
            e.check("Delete permanently (also read-only files)", !s.root.join("delete").exists() && count == 0, text);
            // 13. Trash one file and restore it.
            let file = s.root.join("trash-test.txt");
            let _ = fs::write(&file, "x");
            start(s, e, OpKind::Trash, vec![file], None);
        }),
        finished(),
        act(|s: &mut State, e| {
            let file = s.root.join("trash-test.txt");
            let trashed = task(e, s.task).and_then(|t| t.outcome.as_ref()).map_or(0, |o| o.trashed.len());
            let gone = !file.exists() && trashed == 1;
            let restored =
                gone && e.shared().platform.trash().restore(std::slice::from_ref(&file)).is_empty() && file.exists();
            let (_, text) = errors(e, s.task);
            e.check(
                "Trash: moved there and restored",
                gone && restored,
                format!("trashed={gone} restored={restored} {text}"),
            );
            let ops = crate::ops::Operations::get(e.cx);
            let (summary, active) = (ops.summary(), ops.active_count());
            e.check("No operation left running", active == 0, summary);
            fs_util::remove_tree(&s.root);
        }),
    ]
}

/// Makes the folder `dir` read-only; false when files can still be created in it (Windows ignores the flag on
/// folders, root ignores it everywhere).
fn make_unwritable(dir: &std::path::Path) -> bool {
    fs_util::set_readonly(dir, true);
    let probe = dir.join("probe");
    match fs::write(&probe, "") {
        Ok(()) => {
            let _ = fs::remove_file(probe);
            fs_util::set_readonly(dir, false);
            false
        }
        Err(_) => true,
    }
}

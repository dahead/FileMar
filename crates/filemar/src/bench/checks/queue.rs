//! `FILEMAR_BENCH_ONLY=queue`: the automatic job queue through the process' operation list. A copy that waits for
//! a conflict decision keeps its drive busy; meanwhile a large copy on the same drive waits behind it, a small one
//! slips through, a held one neither starts nor blocks, "Start now" runs one at once, a cancelled waiting one ends
//! without doing anything, and the decision lets the next waiting one start. The jobs view: Ctrl+J shows it with the
//! keyboard, Space holds the selected job, Enter starts it now, a folder opened from it replaces it and Back returns
//! to it. Test data in `<temp>/filemar-queue`.

use super::super::check::{Env, StepFn, act, frames, loaded, sleep, wait_until};
use super::fileops::OP_LIMIT;
use super::fs_util;
use crate::ops::{Operations, Task};
use filemar_core::file_ops::{OpKind, Resolution};
use filemar_core::job_queue::{QueueState, SMALL_BYTES};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Time to look at the jobs view (a screenshot from outside, `scripts/headless.sh shot`).
const LOOK: Duration = Duration::from_millis(1500);

#[derive(Default)]
pub struct State {
    root: PathBuf,
    /// The copy that asks about a conflict, the large one behind it, and the one looked at.
    asking: u64,
    large: u64,
    other: u64,
}

fn task<'a>(e: &'a Env, id: u64) -> Option<&'a Task> {
    Operations::get(e.cx).tasks.iter().find(|t| t.id == id)
}

fn state(e: &Env, id: u64) -> Option<QueueState> {
    task(e, id).map(Task::queue_state)
}

fn finished(e: &Env, id: u64) -> bool {
    task(e, id).is_none_or(Task::is_finished)
}

/// Copies `source` into `target` and returns the operation's id.
fn copy(e: &mut Env, source: PathBuf, target: &Path) -> u64 {
    let origin = e.own_id();
    crate::ops::start(OpKind::Copy, vec![source], Some(target.to_path_buf()), &origin, e.cx);
    Operations::get(e.cx).tasks.last().map_or(0, |t| t.id)
}

fn with_ops(e: &mut Env, f: impl FnOnce(&mut Operations)) {
    f(e.cx.global_mut::<Operations>());
}

/// A file of `len` bytes without writing them (sparse where the file system can).
fn sized_file(path: &Path, len: u64) {
    if let Ok(file) = fs::File::create(path) {
        let _ = file.set_len(len);
    }
}

pub fn steps() -> Vec<StepFn<State>> {
    vec![
        // A copy that asks about a conflict keeps its drive busy.
        act(|s: &mut State, e| {
            s.root = fs_util::fresh_root("queue");
            for dir in ["src", "dst", "dst2"] {
                let _ = fs::create_dir_all(s.root.join(dir));
            }
            let _ = fs::write(s.root.join("src").join("same.txt"), "new");
            let _ = fs::write(s.root.join("dst").join("same.txt"), "old");
            sized_file(&s.root.join("src").join("large.bin"), SMALL_BYTES + (1 << 20));
            let _ = fs::write(s.root.join("src").join("small.txt"), "small");
            let (src, dst) = (s.root.join("src"), s.root.join("dst"));
            s.asking = copy(e, src.join("same.txt"), &dst);
        }),
        wait_until(OP_LIMIT, |s: &mut State, e| task(e, s.asking).is_none_or(|t| t.conflict.is_some())),
        // A large copy on the same drive waits behind it.
        act(|s: &mut State, e| {
            let asks = task(e, s.asking).is_some_and(|t| t.conflict.is_some());
            e.check("A copy asking about a conflict keeps running", asks, format!("{:?}", state(e, s.asking)));
            s.large = copy(e, s.root.join("src").join("large.bin"), &s.root.join("dst2"));
            let waits = task(e, s.large).and_then(Task::waits_for);
            let text = format!("{:?}, waits for {waits:?}", state(e, s.large));
            e.check("A large copy on the same drive waits behind it", waits == Some(s.asking), text);
            s.other = copy(e, s.root.join("src").join("small.txt"), &s.root.join("dst2"));
        }),
        // A small one slips through.
        wait_until(OP_LIMIT, |s: &mut State, e| finished(e, s.other)),
        act(|s: &mut State, e| {
            let copied = s.root.join("dst2").join("small.txt").exists();
            let waiting = state(e, s.large) == Some(QueueState::Waiting);
            e.check("A small copy starts at once", copied && waiting, format!("copied={copied} large waits={waiting}"));
            e.key("ctrl-j");
        }),
        frames(2),
        act(|_: &mut State, e| {
            let shown = e.tabs(|t| t.active_tab().is_jobs());
            let focus = e.focus_contexts();
            e.check("Ctrl+J shows the jobs view with the keyboard", shown && focus.contains("JobsView"), focus);
            e.note("Jobs view: running and waiting");
        }),
        sleep(LOOK),
        // Held: it neither starts nor blocks. The second row is the waiting copy.
        act(|s: &mut State, e| {
            for key in ["down", "down", "space"] {
                e.key(key);
            }
            let held = state(e, s.large) == Some(QueueState::Held);
            e.check("Space holds the selected waiting copy", held, format!("{:?}", state(e, s.large)));
            e.key("space");
            let waits = state(e, s.large) == Some(QueueState::Waiting);
            e.check("Space again lets it wait again", waits, format!("{:?}", state(e, s.large)));
            e.key("enter");
            let runs = matches!(state(e, s.large), Some(QueueState::Running | QueueState::Finished));
            e.check("Enter starts it now", runs, format!("{:?}", state(e, s.large)));
        }),
        wait_until(OP_LIMIT, |s: &mut State, e| finished(e, s.large)),
        // A cancelled waiting copy ends without doing anything.
        act(|s: &mut State, e| {
            let _ = fs::remove_file(s.root.join("dst2").join("large.bin"));
            s.other = copy(e, s.root.join("src").join("large.bin"), &s.root.join("dst2"));
            let id = s.other;
            with_ops(e, |ops| ops.cancel(id));
        }),
        wait_until(OP_LIMIT, |s: &mut State, e| finished(e, s.other)),
        act(|s: &mut State, e| {
            let cancelled = task(e, s.other).is_none_or(Task::is_cancelled);
            let untouched = !s.root.join("dst2").join("large.bin").exists();
            let text = format!("cancelled={cancelled} untouched={untouched}");
            e.check("A cancelled waiting copy ends without copying", cancelled && untouched, text);
            // The decision ends the first copy: the next waiting one starts by itself.
            s.large = copy(e, s.root.join("src").join("large.bin"), &s.root.join("dst2"));
            let asking = s.asking;
            if let Some(t) = e.cx.global_mut::<Operations>().task_mut(asking) {
                t.decide(Resolution::Skip);
            }
        }),
        wait_until(OP_LIMIT, |s: &mut State, e| finished(e, s.large)),
        act(|s: &mut State, e| {
            let copied = s.root.join("dst2").join("large.bin").exists();
            let errors = task(e, s.large).map_or(0, Task::error_count);
            let ok = copied && errors == 0 && finished(e, s.asking);
            e.check("The next waiting copy starts when the drive is free", ok, format!("copied={copied}"));
            let ops = Operations::get(e.cx);
            let (summary, active) = (ops.summary(), ops.active_count());
            e.check("No operation left running", active == 0, summary);
            e.note("Jobs view: finished");
        }),
        sleep(LOOK),
        // A folder opened from the jobs view replaces it; Back returns to it.
        act(|s: &mut State, e| {
            let folder = s.root.join("dst2");
            e.root(|r, _, cx| r.go(folder, cx));
        }),
        loaded(),
        act(|s: &mut State, e| {
            let (path, jobs) = (e.active_path(), e.tabs(|t| t.active_tab().is_jobs()));
            let ok = path == s.root.join("dst2") && !jobs;
            let focus = e.focus_contexts();
            e.check("A folder opened from the jobs view replaces it", ok, format!("{} · {focus}", path.display()));
            e.key("alt-left");
        }),
        frames(2),
        act(|s: &mut State, e| {
            let jobs = e.tabs(|t| t.active_tab().is_jobs());
            e.check("Back returns to the jobs view", jobs, e.active_path().display().to_string());
            with_ops(e, Operations::clear_finished);
            let ops = Operations::get(e.cx);
            let cleared = ops.history.is_empty() && ops.tasks.is_empty();
            e.check("Remove finished empties the list", cleared, format!("{} records", ops.history.len()));
            fs_util::remove_tree(&s.root);
        }),
    ]
}

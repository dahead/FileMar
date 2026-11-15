//! `FILEMAR_BENCH_ONLY=fileops`: file operations end to end through the process' operation list (as the windows
//! start them): copy with identical content, conflicts (skip / replace for all, keep both, content comparison),
//! copy into the same folder and into itself; pause, cancel, unreadable files, move and merge, delete and trash
//! ([`super::fileops_more`]), the copy engine's rules ([`super::fileops_engine`]). Test data in `<temp>/filemar-optest`, removed at the end.

use super::super::check::{Env, Flow, act, frames, step};
use super::fs_util::{self, Rng, digest};
use crate::ops::{Compare, Operations, Task};
use filemar_core::file_ops::{OpKind, Phase, Resolution};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long an operation may take before the check fails.
pub const OP_LIMIT: Duration = Duration::from_secs(20);

#[derive(Default)]
pub struct State {
    pub root: PathBuf,
    pub src: PathBuf,
    pub dst: PathBuf,
    pub big: PathBuf,
    pub src_digest: Vec<String>,
    /// The operation the steps look at.
    pub task: u64,
    pub numbers: (u64, u64),
    /// When the current operation was cancelled.
    pub cancelled: Option<Instant>,
}

impl State {
    pub fn copied(&self) -> PathBuf {
        self.dst.join("source")
    }

    pub fn single(&self) -> PathBuf {
        self.src.join("Folder 1").join("Subfolder café ü1").join("file 3.bin")
    }
}

pub fn task<'a>(e: &'a Env, id: u64) -> Option<&'a Task> {
    Operations::get(e.cx).tasks.iter().find(|t| t.id == id)
}

pub fn task_mut<'a>(e: &'a mut Env, id: u64) -> Option<&'a mut Task> {
    e.cx.global_mut::<Operations>().tasks.iter_mut().find(|t| t.id == id)
}

/// Starts an operation and remembers it as the one to look at.
pub fn start(s: &mut State, e: &mut Env, kind: OpKind, sources: Vec<PathBuf>, target: Option<&Path>) {
    let origin = e.own_id();
    crate::ops::start(kind, sources, target.map(Path::to_path_buf), &origin, e.cx);
    s.task = Operations::get(e.cx).tasks.last().map_or(0, |t| t.id);
}

/// A step that waits until the current operation has finished.
pub fn finished() -> super::super::check::StepFn<State> {
    step(|s: &mut State, e| {
        let done = task(e, s.task).is_none_or(Task::is_finished);
        if e.wait_while(!done, OP_LIMIT) { Flow::Wait } else { Flow::Next }
    })
}

/// A step that waits until the current operation asks about a conflict (or has finished).
pub fn conflict() -> super::super::check::StepFn<State> {
    step(|s: &mut State, e| {
        let asks = task(e, s.task).is_none_or(|t| t.conflict.is_some() || t.is_finished());
        if e.wait_while(!asks, OP_LIMIT) { Flow::Wait } else { Flow::Next }
    })
}

/// Answers the current operation's conflict.
pub fn decide(s: &State, e: &mut Env, resolution: Resolution, for_all: bool) {
    if let Some(t) = task_mut(e, s.task) {
        if let Some(c) = &mut t.conflict {
            c.for_all = for_all;
        }
        t.decide(resolution);
    }
}

pub fn errors(e: &Env, id: u64) -> (usize, String) {
    task(e, id)
        .and_then(|t| t.outcome.as_ref())
        .map_or((usize::MAX, "no outcome".into()), |o| (o.errors.len(), o.errors_text()))
}

fn create_data(s: &mut State) -> std::io::Result<()> {
    s.root = fs_util::fresh_root("optest");
    s.src = s.root.join("source");
    s.dst = s.root.join("target");
    s.big = s.root.join("big");
    let mut rng = Rng::new(42);
    // 3 levels, 600 small files; the subfolder names contain non-ASCII characters on purpose.
    for a in 0..6 {
        for b in 0..4 {
            let dir = s.src.join(format!("Folder {a}")).join(format!("Subfolder café ü{b}"));
            fs::create_dir_all(&dir)?;
            for i in 0..25 {
                let len = (rng.next() % 40_000) as usize;
                fs::write(dir.join(format!("file {i}.bin")), rng.bytes(len))?;
            }
        }
    }
    fs::create_dir_all(s.src.join("empty"))?;
    fs::write(s.src.join("read-only.txt"), "ro")?;
    fs_util::set_readonly(&s.src.join("read-only.txt"), true);
    fs::write(s.src.join(".hidden.txt"), "h")?;
    fs::create_dir_all(&s.big)?;
    let mut big = Vec::with_capacity(200 << 20);
    while big.len() < 200 << 20 {
        big.extend_from_slice(&rng.bytes(1 << 20));
    }
    fs::write(s.big.join("big.bin"), big)?;
    fs::create_dir_all(&s.dst)?;
    s.src_digest = digest(&s.src);
    Ok(())
}

pub fn steps() -> Vec<super::super::check::StepFn<State>> {
    let mut steps = vec![
        act(|s: &mut State, e| match create_data(s) {
            Ok(()) => e.note(format!("Test data in {}", s.root.display())),
            Err(err) => e.check("Create test data", false, err.to_string()),
        }),
        // 1. Copy a folder.
        act(|s: &mut State, e| {
            let (src, dst) = (s.src.clone(), s.dst.clone());
            start(s, e, OpKind::Copy, vec![src], Some(&dst));
        }),
        finished(),
        act(|s: &mut State, e| {
            let ms = task(e, s.task).map_or(0, |t| t.started.elapsed().as_millis());
            let (count, text) = errors(e, s.task);
            let copied = s.copied();
            let same = digest(&copied) == s.src_digest && copied.join("empty").is_dir();
            e.check(&format!("Copy: 603 items within {ms} ms, content identical"), same && count == 0, text);
            let ro = fs::metadata(copied.join("read-only.txt")).is_ok_and(|m| m.permissions().readonly());
            e.check("Copy: read-only flag and hidden file kept", ro && copied.join(".hidden.txt").exists(), "");
        }),
        // A job is reported when it ends, not with the next progress poll (every 200 ms): the paused copy is
        // polled right after this step, the cancel follows one frame later (cancelling wakes nothing itself).
        act(|s: &mut State, e| {
            let (big, quick) = (s.big.join("big.bin"), s.root.join("quick"));
            let _ = fs::create_dir_all(&quick);
            start(s, e, OpKind::Copy, vec![big], Some(&quick));
            super::fileops_more::until_some_bytes(s, e);
            if let Some(t) = task_mut(e, s.task) {
                t.toggle_pause();
            }
        }),
        act(|s: &mut State, e| {
            let at = Instant::now();
            if let Some(t) = task_mut(e, s.task) {
                t.cancel();
            }
            // Watch the worker closely until it has ended (blocking: the panel cannot see the end meanwhile).
            let ended = |e: &Env| {
                task(e, s.task).is_none_or(|t| matches!(t.progress_now().phase, Phase::Done | Phase::Cancelled))
            };
            while !ended(e) && at.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_micros(200));
            }
            s.numbers.1 = at.elapsed().as_millis() as u64;
            s.cancelled = Some(Instant::now());
        }),
        // Timed in the waiting step itself: the step after it runs a frame later (50 ms at the low frame rate).
        step(|s: &mut State, e| {
            let done = task(e, s.task).is_none_or(Task::is_finished);
            if done {
                s.numbers.0 = s.cancelled.map_or(u64::MAX, |at| at.elapsed().as_millis() as u64);
            }
            if e.wait_while(!done, OP_LIMIT) { Flow::Wait } else { Flow::Next }
        }),
        act(|s: &mut State, e| {
            let (ms, worker) = s.numbers;
            let gone = !s.root.join("quick").join("big.bin").exists();
            let label = format!("A cancelled job is reported {ms} ms after it ended (limit 100 ms)");
            e.check(&label, gone && ms < 100, format!("the worker ended {worker} ms after the cancel"));
        }),
        // 2. Again: conflicts, "Skip" for all.
        act(|s: &mut State, e| {
            let changed = s.copied().join("Folder 0").join("Subfolder café ü0").join("file 0.bin");
            let _ = fs::write(changed, "changed");
            let (src, dst) = (s.src.clone(), s.dst.clone());
            start(s, e, OpKind::Copy, vec![src], Some(&dst));
        }),
        conflict(),
        act(|s: &mut State, e| {
            let shown = task(e, s.task).and_then(|t| t.conflict.as_ref()).map(|c| c.conflict.target.clone());
            e.check(
                "Conflict is reported (the operation waits, no modal prompt)",
                shown.is_some(),
                format!("{shown:?}"),
            );
            decide(s, e, Resolution::Skip, true);
        }),
        finished(),
        act(|s: &mut State, e| {
            let changed = s.copied().join("Folder 0").join("Subfolder café ü0").join("file 0.bin");
            let kept = fs::read(changed).is_ok_and(|b| b == b"changed");
            let (count, text) = errors(e, s.task);
            e.check("Skip for all: target unchanged", kept && count == 0, text);
        }),
        // 3. Replace for all (also the read-only target).
        act(|s: &mut State, e| {
            let (src, dst) = (s.src.clone(), s.dst.clone());
            start(s, e, OpKind::Copy, vec![src], Some(&dst));
        }),
        conflict(),
        act(|s: &mut State, e| decide(s, e, Resolution::Replace, true)),
        finished(),
        act(|s: &mut State, e| {
            let (count, text) = errors(e, s.task);
            let same = digest(&s.copied()) == s.src_digest;
            e.check("Replace for all: content identical again (also read-only)", same && count == 0, text);
        }),
        // 4. A single file twice: conflict details, content comparison, keep both.
        act(|s: &mut State, e| {
            let (one, dst) = (s.single(), s.dst.clone());
            start(s, e, OpKind::Copy, vec![one], Some(&dst));
        }),
        finished(),
        act(|s: &mut State, e| {
            let (one, dst) = (s.single(), s.dst.clone());
            start(s, e, OpKind::Copy, vec![one], Some(&dst));
        }),
        conflict(),
        act(|s: &mut State, e| {
            let (single, dst) = (s.single(), s.dst.clone());
            let wake = Operations::get(e.cx).wake().clone();
            let Some(c) = task_mut(e, s.task).and_then(|t| t.conflict.as_mut()) else {
                return e.check("Conflict for a single file", false, "none");
            };
            let ok = c.conflict.same_size()
                && c.conflict.source.parent() == single.parent()
                && c.conflict.target.parent() == Some(dst.as_path());
            let detail = format!("{} -> {}", c.conflict.source.display(), c.conflict.target.display());
            c.start_compare(&wake);
            e.check("Conflict data: source and target folder, same size", ok, detail);
        }),
        compared(),
        act(|s: &mut State, e| {
            let result = compare_result(e, s.task);
            e.check("Content comparison: identical", result == Some(Ok(true)), format!("{result:?}"));
            decide(s, e, Resolution::KeepBoth, false);
        }),
        finished(),
        act(|s: &mut State, e| {
            let both = s.dst.join("file 3 (2).bin");
            e.check("Keep both: \"file 3 (2).bin\"", both.exists(), "");
            // Same size, different content.
            let target = s.dst.join("file 3.bin");
            if let Ok(mut bytes) = fs::read(&target)
                && let Some(last) = bytes.last_mut()
            {
                *last ^= 0xff;
                let _ = fs::write(&target, bytes);
            }
            let (one, dst) = (s.single(), s.dst.clone());
            start(s, e, OpKind::Copy, vec![one], Some(&dst));
        }),
        conflict(),
        act(|s: &mut State, e| {
            let wake = Operations::get(e.cx).wake().clone();
            let fresh =
                task(e, s.task).and_then(|t| t.conflict.as_ref()).is_some_and(|c| matches!(c.compare, Compare::None));
            e.check("A new conflict starts without a comparison result", fresh, "");
            if let Some(c) = task_mut(e, s.task).and_then(|t| t.conflict.as_mut()) {
                c.start_compare(&wake);
            }
        }),
        compared(),
        act(|s: &mut State, e| {
            let result = compare_result(e, s.task);
            e.check(
                "Content comparison: same size, different content",
                result == Some(Ok(false)),
                format!("{result:?}"),
            );
            decide(s, e, Resolution::Replace, false);
        }),
        finished(),
        act(|s: &mut State, e| {
            let same = fs::read(s.dst.join("file 3.bin")).ok() == fs::read(s.single()).ok();
            e.check("Replace after the comparison: content identical again", same, "");
            // 5. Into the same folder: " - Copy".
            let sources = vec![s.dst.join("file 3.bin"), s.copied()];
            let dst = s.dst.clone();
            start(s, e, OpKind::Copy, sources, Some(&dst));
        }),
        finished(),
        act(|s: &mut State, e| {
            let file = s.dst.join("file 3 - Copy.bin").exists();
            let folder = digest(&s.dst.join("source - Copy")) == s.src_digest;
            e.check("Same folder: \"file 3 - Copy.bin\" and \"source - Copy\"", file && folder, "");
            // 6. A folder into itself: refused before anything starts, the reason in the status bar.
            let (src, inner) = (s.src.clone(), s.src.join("Folder 0"));
            s.task = 0;
            let before = Operations::get(e.cx).tasks.len();
            start(s, e, OpKind::Copy, vec![src], Some(&inner));
            let started = Operations::get(e.cx).tasks.len() != before;
            e.check("Copy a folder into itself: no operation starts", !started, "");
        }),
        frames(3),
        act(|s: &mut State, e| {
            let message = e.read(|r, cx| r.bench_message(cx)).unwrap_or_default();
            let copied = s.src.join("Folder 0").join("source").exists();
            // In the language of the window, like the status bar shows it.
            let expected = filemar_core::tf!("“{}” cannot be copied or moved into itself", "source");
            let ok = message == expected && !copied;
            e.check("Copy a folder into itself: refused with a message, nothing copied", ok, message);
        }),
    ];
    steps.extend(super::fileops_engine::steps());
    steps.extend(super::fileops_more::steps());
    steps
}

/// A step that waits until the content comparison of the current conflict has a result.
fn compared() -> super::super::check::StepFn<State> {
    step(|s: &mut State, e| {
        let running =
            task(e, s.task).and_then(|t| t.conflict.as_ref()).is_some_and(|c| !matches!(c.compare, Compare::Done(_)));
        if e.wait_while(running, OP_LIMIT) { Flow::Wait } else { Flow::Next }
    })
}

fn compare_result(e: &Env, id: u64) -> Option<Result<bool, String>> {
    match &task(e, id)?.conflict.as_ref()?.compare {
        Compare::Done(result) => Some(result.clone()),
        _ => None,
    }
}

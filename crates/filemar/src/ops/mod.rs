//! Background file operations of the whole process (copy, move, delete, move to trash, and the other jobs of
//! [`JobSpec`]: archives, links, new items, renames), as a GPUI global: started by any window ([`start`],
//! [`start_job`]), each shown as a card at the bottom of one window's file list ([`card`], [`Task::card`]) and
//! summarized in every window's status bar. Each operation runs on its own thread (`filemar_fs::transfer`); one
//! foreground task polls their progress while something runs and sleeps otherwise (workers wake it through
//! [`Wake`], and every job when it ends, so a finished job is reported at once and not with the next poll). Windows
//! observe the global; finished operations hand their undo entry to the window that started them
//! ([`Operations::take_undo`]). A card appears once its operation runs longer than 1.5 s, waits in the queue,
//! waits for a decision or ends with failed items; a finished card without errors goes away by itself after 5 s.
//! Long jobs on the same drive run one after another ([`queue`]).
#![allow(clippy::multiple_inherent_impl, clippy::partial_pub_fields, reason = "migrated in M6")]

pub(crate) mod card;
pub(crate) mod clip;
pub(crate) mod conflict;
pub(crate) mod history;
pub(crate) mod look;
pub(crate) mod progress;
mod queue;
pub(crate) mod rename;
mod spec;
mod task;
mod trash_jobs;
mod visible;

pub(crate) use history::JobRecord;
pub(crate) use spec::{JobBody, JobSpec};
pub(crate) use task::Task;
pub(crate) use visible::expire;

use filemar_core::undo::UndoEntry;
use filemar_fs::path::PathCase;
use filemar_fs::transfer::{self, ConflictPolicy, FixedDecision, OpContext, OpKind};
use filemar_i18n::t;
use filemar_i18n::tf;
use futures::StreamExt as _;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use gpui::{App, BorrowAppContext as _, Global};
use progress::Glide;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// A running operation shows its card in its window after this long.
const AUTO_SHOW_AFTER: Duration = Duration::from_millis(1500);
/// A finished card without errors goes away after this long.
const DONE_SHOWN: Duration = crate::theme::metrics::OPS_DONE_SHOWN;
/// Progress is polled this often while operations run.
pub(crate) const POLL_INTERVAL: Duration = Duration::from_millis(200);

/// Changed folders kept for windows that look later.
const MAX_CHANGED: usize = 64;

/// Wakes the poll task (a content comparison finished, an operation started).
pub(crate) type Wake = UnboundedSender<()>;

pub(crate) struct Operations {
    case: PathCase,
    pub(crate) tasks: Vec<Task>,
    /// Finished operations whose card is gone, newest first (the jobs view lists them).
    pub(crate) history: std::collections::VecDeque<JobRecord>,
    next_id: u64,
    /// Undo entries of finished operations with the window that started them and the operation's id.
    undo: Vec<(String, UndoEntry, u64)>,
    /// (from, to) of moved items: folder colors follow them.
    pub(crate) moved: Vec<(PathBuf, PathBuf)>,
    /// Bumped whenever an operation finishes (search results check their hits then).
    pub(crate) finished: u64,
    /// Folders changed by finished operations, with the `finished` count after each (the newest few).
    pub(crate) changed: Vec<(u64, PathBuf)>,
    /// The overall progress bar's shown value.
    pub(crate) total_glide: Glide,
    /// Operations refused before they started, as (window, message) for the window's status bar.
    refused: Vec<(String, String)>,
    /// The window whose cards are under the pointer: its finished cards stay until the pointer leaves.
    hover: Option<String>,
    wake: Wake,
    /// Taken by the poll task when it starts.
    wake_rx: Option<UnboundedReceiver<()>>,
}

impl Global for Operations {}

/// Runs `f` on task `id` of the global (a button of its card was pressed).
pub(super) fn with_task(id: u64, cx: &mut App, f: impl FnOnce(&mut Task)) {
    cx.update_global::<Operations, _>(|ops, _| {
        if let Some(task) = ops.task_mut(id) {
            f(task);
        }
    });
}

/// Makes sure the global and its poll task exist (called by every window when it opens).
pub(crate) fn init(cx: &mut App) {
    if cx.has_global::<Operations>() {
        return;
    }
    let platform = filemar_platform::current();
    let (wake, rx) = unbounded();
    cx.set_global(Operations {
        case: platform.path_case(),
        tasks: Vec::new(),
        history: Default::default(),
        next_id: 1,
        undo: Vec::new(),
        moved: Vec::new(),
        finished: 0,
        changed: Vec::new(),
        total_glide: Glide::default(),
        refused: Vec::new(),
        hover: None,
        wake,
        wake_rx: Some(rx),
    });
    let mut rx = cx.update_global::<Operations, _>(|ops, _| ops.wake_rx.take()).expect("taken once");
    cx.spawn(async move |cx| {
        loop {
            // Read only: updating the global would tell every window (and redraw them) for nothing.
            let busy = cx.read_global::<Operations, _>(|ops, _| ops.busy());
            if busy {
                let timer = cx.background_executor().timer(POLL_INTERVAL);
                futures::future::select(timer, rx.next()).await;
            } else if rx.next().await.is_none() {
                break;
            }
            while rx.try_recv().is_ok() {}
            let ended = cx.update_global::<Operations, _>(|ops, _| ops.poll());
            if ended {
                // Its card goes away once it has been seen long enough.
                cx.spawn(async move |cx| {
                    cx.background_executor().timer(DONE_SHOWN).await;
                    cx.update(expire);
                })
                .detach();
            }
        }
    })
    .detach();
}

/// Starts an operation for the window with session id `origin`; the user decides its conflicts.
pub(crate) fn start(kind: OpKind, sources: Vec<PathBuf>, target: Option<PathBuf>, origin: &str, cx: &mut App) {
    start_transfer(kind, sources, target, ConflictPolicy::Ask, origin, cx);
}

/// Starts a copy, move, trash or delete for window `origin`; `conflict` answers its conflicts. A path neither on this
/// computer nor on a server is refused before anything happens, like a folder into itself.
pub(crate) fn start_transfer(
    kind: OpKind,
    sources: Vec<PathBuf>,
    target: Option<PathBuf>,
    conflict: ConflictPolicy,
    origin: &str,
    cx: &mut App,
) {
    if sources.is_empty() {
        return;
    }
    match JobSpec::transfer(kind, sources, target) {
        Some(spec) => start_job(spec, conflict, origin, cx),
        None => {
            init(cx);
            let text = t("common.not_on_this_computer").to_owned();
            cx.update_global::<Operations, _>(|ops, _| ops.refuse(origin, text));
        }
    }
}

/// Starts `spec` on the undo stack of window `origin`; `conflict` answers its conflicts.
pub(crate) fn start_job(spec: JobSpec, conflict: ConflictPolicy, origin: &str, cx: &mut App) {
    init(cx);
    let mounts = crate::shared::current_volumes(cx);
    cx.update_global::<Operations, _>(|ops, _| ops.start(spec, conflict, origin, &mounts));
}

impl Operations {
    pub(crate) fn get(cx: &App) -> &Operations {
        cx.global::<Operations>()
    }

    /// `mounts`: mount points of the drives, longest first (the job's drives are found among them).
    fn start(&mut self, spec: JobSpec, conflict: ConflictPolicy, origin: &str, mounts: &[PathBuf]) {
        if spec.is_empty() {
            return;
        }
        // A folder into itself is refused before anything happens (the job would only collect errors).
        if let Some(source) = spec.folder_into_itself(self.case) {
            let name = source.name().map_or_else(|| source.to_path_buf().to_string_lossy().into_owned(), Into::into);
            return self.refuse(origin, tf!("common.cannot_copied_moved_into", name));
        }
        let (conflicts, receiver) = match conflict {
            ConflictPolicy::Ask => {
                let (handler, receiver) = transfer::channel_handler();
                (handler, Some(receiver))
            }
            ConflictPolicy::Fixed(resolution) => {
                (std::sync::Arc::new(FixedDecision(resolution)) as std::sync::Arc<_>, None)
            }
        };
        let (trash, files) = (filemar_platform::current().trash_bin().trash(), filemar_platform::current().files());
        let ctx = OpContext { case: self.case, trash, files, conflicts, hub: Some(filemar_remote::hub()) };
        let text = spec.text(filemar_platform::current().capabilities().trash_name);
        let paths = spec.drive_paths();
        let drives = transfer::queue_drives(paths.iter().map(PathBuf::as_path), mounts, self.case);
        let mut task = Task::new(self.next_id, origin.to_owned(), text, drives, receiver);
        if task.kind.queues(&task.drives) {
            task.waiting = Some(queue::Waiting::new(spec, ctx));
        } else {
            match self.spawn(spec, ctx) {
                Ok(job) => task.launch(job),
                // Reported like a refused operation: in the window's status bar (a release build has no console).
                Err(e) => return self.refuse(origin, tf!("ops.cannot_start_operation", e)),
            }
        }
        if self.active_count() == 0 {
            self.total_glide.reset();
        }
        self.tasks.push(task);
        self.next_id += 1;
        self.schedule();
        let _ = self.wake.unbounded_send(());
    }

    /// Tells window `origin` in its status bar that an operation did not start.
    fn refuse(&mut self, origin: &str, text: String) {
        self.refused.push((origin.to_owned(), text));
        let _ = self.wake.unbounded_send(());
    }

    /// Starts `spec`'s worker; its end wakes the poll task.
    fn spawn(&self, spec: JobSpec, ctx: OpContext) -> std::io::Result<filemar_core::job::Job> {
        let job = spec.start(ctx)?;
        let wake = self.wake.clone();
        job.on_end(move || {
            let _ = wake.unbounded_send(());
        });
        Ok(job)
    }

    pub(crate) fn wake(&self) -> &Wake {
        &self.wake
    }

    /// Something to poll: an operation runs, a content comparison is pending, or a waiting one needs it.
    fn busy(&self) -> bool {
        self.tasks.iter().any(|t| {
            let running = !t.is_finished() && !t.is_waiting();
            running || Self::waiting_needs_poll(t) || t.conflict.as_ref().is_some_and(|c| c.is_comparing())
        })
    }

    /// Operations not finished yet: running, paused or waiting in the queue.
    pub(crate) fn active(&self) -> impl Iterator<Item = &Task> {
        self.tasks.iter().filter(|t| !t.is_finished())
    }

    /// Operations whose worker runs (also paused ones), not the waiting ones.
    pub(crate) fn running(&self) -> impl Iterator<Item = &Task> {
        self.active().filter(|t| !t.is_waiting())
    }

    pub(crate) fn active_count(&self) -> usize {
        self.active().count()
    }

    pub(crate) fn any_conflict(&self) -> bool {
        self.tasks.iter().any(|t| t.conflict.is_some())
    }

    pub(crate) fn error_count(&self) -> usize {
        self.tasks.iter().map(Task::error_count).sum()
    }

    /// Takes progress, conflicts and outcomes of the running operations; true when one has just ended.
    fn poll(&mut self) -> bool {
        let now = Instant::now();
        let mut ended = false;
        let queued = self.tasks.iter().any(Task::is_waiting);
        for task in &mut self.tasks {
            Self::show_waiting(task, now);
            if task.poll(now).is_some()
                && let Some(outcome) = &task.outcome
            {
                ended = true;
                self.finished += 1;
                let seq = self.finished;
                self.changed.extend(task.folders.iter().map(|f| (seq, f.clone())));
                if self.changed.len() > MAX_CHANGED {
                    self.changed.drain(..self.changed.len() - MAX_CHANGED);
                }
                self.moved.extend(outcome.moved.iter().cloned());
                // An operation whose window closed (no origin) keeps no undo entry: no window would take it.
                if let Some(entry) = task.undo.take()
                    && !task.origin.is_empty()
                {
                    self.undo.push((task.origin.clone(), entry, task.id));
                }
                continue;
            }
            let running = !task.is_finished() && !task.is_waiting();
            if running && !task.auto_shown && now.duration_since(task.started) >= AUTO_SHOW_AFTER {
                task.auto_shown = true;
                if task.card.is_none() {
                    task.wants_card.get_or_insert(now);
                }
            }
        }
        // A job ended or a count came back: the queue decides again.
        if queued {
            self.schedule();
        }
        let fraction = self.fraction();
        self.total_glide.set(fraction, now);
        ended
    }

    /// Messages of operations `window` started that were refused before they began.
    pub(crate) fn take_refused(&mut self, window: &str) -> Vec<String> {
        let mut taken = Vec::new();
        self.refused.retain(|(origin, text)| {
            if origin == window {
                taken.push(text.clone());
                false
            } else {
                true
            }
        });
        taken
    }

    pub(crate) fn has_refused_for(&self, window: &str) -> bool {
        self.refused.iter().any(|(origin, _)| origin == window)
    }

    /// Whether `window` has undo entries waiting ([`Operations::take_undo`]).
    pub(crate) fn has_undo_for(&self, window: &str) -> bool {
        self.undo.iter().any(|(origin, ..)| origin == window)
    }

    /// Undo entries of operations started by `window`, with the operation's id.
    pub(crate) fn take_undo(&mut self, window: &str) -> Vec<(UndoEntry, u64)> {
        let mut taken = Vec::new();
        self.undo.retain(|(origin, entry, id)| {
            if origin == window {
                taken.push((entry.clone(), *id));
                false
            } else {
                true
            }
        });
        taken
    }

    /// Overall progress of the running operations (0..=1), by bytes where known.
    pub(crate) fn fraction(&self) -> f32 {
        let (mut done, mut total, mut items_done, mut items_total) = (0u64, 0u64, 0u64, 0u64);
        for t in self.running() {
            done += t.snapshot.done_bytes;
            total += t.snapshot.total_bytes;
            items_done += t.snapshot.done_items;
            items_total += t.snapshot.total_items;
        }
        let (d, t) = if total > 0 { (done, total) } else { (items_done, items_total) };
        if t == 0 { 0.0 } else { (d as f64 / t as f64).min(1.0) as f32 }
    }

    /// Still counting what to do (no totals yet).
    pub(crate) fn is_indeterminate(&self) -> bool {
        self.running().all(|t| t.snapshot.phase == transfer::Phase::Scanning)
    }

    /// One line for the status bar.
    pub(crate) fn summary(&self) -> String {
        let (running, waiting) = (self.running().count(), self.waiting_count());
        let percent = (self.fraction() * 100.0).floor() as u32;
        if self.any_conflict() {
            return t("ops.waiting_decision").to_owned();
        }
        let line = match running {
            0 if waiting > 0 => return filemar_i18n::tn!("ops.jobs_waiting", waiting),
            0 => match self.error_count() {
                0 if self.tasks.is_empty() => t("ops.no_file_operations").to_owned(),
                0 => t("ops.all_file_operations_done").to_owned(),
                n => filemar_i18n::tn!("ops.file_operations_finished_errors", n),
            },
            1 => {
                let task = self.running().next().map_or("", Task::title);
                format!("{task} · {percent} %")
            }
            n => tf!("ops.operations_percent", n, percent),
        };
        match waiting {
            0 => line,
            n => format!("{line} · {}", filemar_i18n::tn!("ops.n_waiting", n)),
        }
    }

    /// Every error of every operation, grouped by operation.
    pub(crate) fn all_errors_text(&self) -> String {
        let mut text = String::new();
        for t in self.tasks.iter().filter(|t| t.error_count() > 0) {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(t.title());
            text.push('\n');
            text.push_str(&t.errors_text);
            text.push('\n');
        }
        text
    }

    /// Operations that Pause all acts on: running and not waiting for a decision.
    fn pausable(&self) -> impl Iterator<Item = &Task> {
        self.active().filter(|t| t.conflict.is_none())
    }

    /// Whether Pause all has anything to act on.
    pub(crate) fn any_pausable(&self) -> bool {
        self.pausable().next().is_some()
    }

    pub(crate) fn all_paused(&self) -> bool {
        self.pausable().all(Task::is_paused)
    }

    /// Pause all / Resume all (waiting jobs are held / let go as well).
    pub(crate) fn pause_or_resume_all(&mut self) {
        let all_paused = self.all_paused();
        for t in self.tasks.iter_mut().filter(|t| !t.is_finished()) {
            if t.is_paused() == all_paused && (all_paused || t.conflict.is_none()) {
                t.toggle_pause();
            }
        }
        self.schedule();
        let _ = self.wake.unbounded_send(());
    }

    pub(crate) fn cancel_all(&mut self) {
        for t in self.tasks.iter_mut().filter(|t| !t.is_finished()) {
            t.cancel();
        }
        let _ = self.wake.unbounded_send(());
    }

    pub(crate) fn remove_finished(&mut self) {
        self.retire(Task::is_finished);
    }

    pub(crate) fn remove(&mut self, id: u64) {
        self.retire(|t| t.id == id && t.is_finished());
    }

    pub(crate) fn task_mut(&mut self, id: u64) -> Option<&mut Task> {
        self.tasks.iter_mut().find(|t| t.id == id)
    }
}

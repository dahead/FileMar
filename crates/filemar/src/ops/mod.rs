//! Background file operations of the whole process (copy, move, delete, move to trash): started by any window,
//! listed in the "File operations" panel ([`panel`]) and summarized in every window's status bar. Each operation
//! runs on its own thread (`filemar_core::file_ops`); the windows poll the progress while something runs.
//! Finished operations hand their undo entry to the window that started them.

mod card;
mod panel;
mod task;

pub use card::progress_bar;
pub use panel::show_panel;
pub use task::{Compare, Task};

use filemar_core::file_ops::{self, OpContext, OpKind, OpRequest, Operation};
use filemar_core::i18n::t;
use filemar_core::paths::PathCase;
use filemar_core::tf;
use filemar_core::undo::UndoEntry;
use filemar_platform::Platform;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// A running operation opens the panel in its window after this long (FileMan: 1.5 s).
const AUTO_OPEN_AFTER: Duration = Duration::from_millis(1500);
/// A task that wants the panel and whose window does not take it within this time goes to any window
/// (its window was closed).
const CLAIM_GRACE: Duration = Duration::from_millis(500);
/// Progress is polled this often while operations run.
pub const POLL_INTERVAL: Duration = Duration::from_millis(200);

pub struct Operations {
    platform: &'static dyn Platform,
    case: PathCase,
    pub tasks: Vec<Task>,
    next_id: u64,
    /// Undo entries of finished operations with the window that started them.
    undo: Vec<(String, UndoEntry)>,
    /// (from, to) of moved items: folder colors follow them.
    pub moved: Vec<(PathBuf, PathBuf)>,
    /// Instant of the last poll, so several windows polling in one frame do the work once.
    polled: Option<Instant>,
    /// Bumped whenever an operation finishes (search results check their hits then).
    pub finished: u64,
}

impl Operations {
    pub fn new(platform: &'static dyn Platform) -> Self {
        Self {
            platform,
            case: platform.path_case(),
            tasks: Vec::new(),
            next_id: 1,
            undo: Vec::new(),
            moved: Vec::new(),
            finished: 0,
            polled: None,
        }
    }

    /// Starts an operation for the window `origin`.
    pub fn start(&mut self, kind: OpKind, sources: Vec<PathBuf>, target: Option<PathBuf>, origin: &str) {
        if sources.is_empty() {
            return;
        }
        let (conflicts, receiver) = file_ops::channel_handler();
        let ctx = OpContext { case: self.case, trash: self.platform.trash(), conflicts };
        let op = Operation::start(OpRequest { kind, sources, target }, ctx);
        let trash = self.platform.capabilities().trash_name;
        self.tasks.push(Task::new(self.next_id, origin.to_owned(), op, receiver, trash));
        self.next_id += 1;
    }

    /// Operations still running.
    pub fn active(&self) -> impl Iterator<Item = &Task> {
        self.tasks.iter().filter(|t| !t.is_finished())
    }

    pub fn active_count(&self) -> usize {
        self.active().count()
    }

    pub fn any_conflict(&self) -> bool {
        self.tasks.iter().any(|t| t.conflict.is_some())
    }

    pub fn error_count(&self) -> usize {
        self.tasks.iter().map(Task::error_count).sum()
    }

    /// Takes progress, conflicts and outcomes of the running operations (at most once per frame).
    pub fn poll(&mut self) {
        let now = Instant::now();
        if self.polled.is_some_and(|p| now.duration_since(p) < Duration::from_millis(4)) {
            return;
        }
        self.polled = Some(now);
        for task in &mut self.tasks {
            let kind = task.kind;
            if let Some(outcome) = task.poll(now) {
                self.finished += 1;
                if kind == OpKind::Move {
                    self.moved.extend(outcome.moved.iter().cloned());
                }
                if let Some(entry) = UndoEntry::from_outcome(kind, outcome) {
                    self.undo.push((task.origin.clone(), entry));
                }
                continue;
            }
            if !task.is_finished() && !task.auto_opened && now.duration_since(task.started) >= AUTO_OPEN_AFTER {
                task.auto_opened = true;
                task.wants_panel.get_or_insert(now);
            }
        }
    }

    /// Undo entries of operations started by `window`.
    pub fn take_undo(&mut self, window: &str) -> Vec<UndoEntry> {
        let mut taken = Vec::new();
        self.undo.retain(|(origin, entry)| {
            if origin == window {
                taken.push(entry.clone());
                false
            } else {
                true
            }
        });
        taken
    }

    /// Whether `window` should open the panel now (an operation of it takes long or waits for a decision).
    /// The request is consumed.
    pub fn claim_panel(&mut self, window: &str) -> bool {
        let now = Instant::now();
        let mut claimed = false;
        for task in &mut self.tasks {
            if let Some(since) = task.wants_panel
                && (task.origin == window || now.duration_since(since) >= CLAIM_GRACE)
            {
                task.wants_panel = None;
                claimed = true;
            }
        }
        claimed
    }

    /// Overall progress of the running operations (0..=1), by bytes where known.
    pub fn fraction(&self) -> f32 {
        let (mut done, mut total, mut items_done, mut items_total) = (0u64, 0u64, 0u64, 0u64);
        for t in self.active() {
            done += t.snapshot.done_bytes;
            total += t.snapshot.total_bytes;
            items_done += t.snapshot.done_items;
            items_total += t.snapshot.total_items;
        }
        let (d, t) = if total > 0 { (done, total) } else { (items_done, items_total) };
        if t == 0 { 0.0 } else { (d as f64 / t as f64).min(1.0) as f32 }
    }

    /// Still counting what to do (no totals yet).
    pub fn is_indeterminate(&self) -> bool {
        self.active().all(|t| t.snapshot.phase == file_ops::Phase::Scanning)
    }

    /// One line for the status bar and the panel header.
    pub fn summary(&self) -> String {
        let active = self.active_count();
        let percent = (self.fraction() * 100.0).floor() as u32;
        if self.any_conflict() {
            return t("File operations: waiting for a decision").to_owned();
        }
        match active {
            0 => match self.error_count() {
                0 if self.tasks.is_empty() => t("No file operations").to_owned(),
                0 => t("All file operations are done").to_owned(),
                1 => t("File operations finished with 1 error").to_owned(),
                n => tf!("File operations finished with {} errors", n),
            },
            1 => {
                let task = self.active().next().map_or("", Task::title);
                format!("{task} – {percent} %")
            }
            n => tf!("{} file operations – {} %", n, percent),
        }
    }

    /// Every error of every operation, grouped by operation.
    pub fn all_errors_text(&self) -> String {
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

    pub fn pause_or_resume_all(&mut self) {
        let all_paused = self.active().all(|t| t.is_paused() || t.conflict.is_some());
        for t in self.tasks.iter_mut().filter(|t| !t.is_finished()) {
            if all_paused {
                t.control.resume();
            } else if t.conflict.is_none() {
                t.control.pause();
            }
        }
    }

    pub fn cancel_all(&mut self) {
        for t in self.tasks.iter_mut().filter(|t| !t.is_finished()) {
            t.cancel();
        }
    }

    pub fn remove_finished(&mut self) {
        self.tasks.retain(|t| !t.is_finished());
    }

    pub fn remove(&mut self, id: u64) {
        self.tasks.retain(|t| t.id != id || !t.is_finished());
    }
}

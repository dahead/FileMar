//! Background file operations of the whole process (copy, move, delete, move to trash, and the other jobs of
//! [`JobSpec`]: archives, links, new items, renames), as a GPUI global: started by any window ([`start`],
//! [`start_job`]), each shown as a card at the bottom of one window's file list ([`card`], [`Task::card`]) and
//! summarized in every window's status bar. Each operation runs on its own thread (`filemar_core::file_ops`); one
//! foreground task polls their progress while something runs and sleeps otherwise (workers wake it through
//! [`Wake`], and every job when it ends, so a finished job is reported at once and not with the next poll). Windows
//! observe the global; finished operations hand their undo entry to the window that started them
//! ([`Operations::take_undo`]). A card appears once its operation runs longer than 1.5 s, waits for a decision or
//! ends with failed items; a finished card without errors goes away by itself after 5 s.

pub mod card;
pub mod clip;
mod conflict;
pub mod look;
mod plugin;
pub mod progress;
mod spec;
mod task;
mod trash_jobs;
mod visible;

pub use plugin::{PluginOwner, PluginResult};
pub use spec::JobSpec;
pub use task::{Compare, Task};
pub use visible::expire;

use filemar_core::file_ops::{self, ConflictPolicy, FixedDecision, OpContext, OpKind};
use filemar_core::i18n::t;
use filemar_core::paths::PathCase;
use filemar_core::tf;
use filemar_core::undo::UndoEntry;
use filemar_platform::Platform;
use futures::StreamExt as _;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use gpui::{App, BorrowAppContext as _, Global};
use progress::Glide;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// A running operation shows its card in its window after this long (FileMan: 1.5 s).
const AUTO_SHOW_AFTER: Duration = Duration::from_millis(1500);
/// A finished card without errors goes away after this long.
const DONE_SHOWN: Duration = crate::theme::metrics::OPS_DONE_SHOWN;
/// Progress is polled this often while operations run.
pub const POLL_INTERVAL: Duration = Duration::from_millis(200);

/// Changed folders kept for windows that look later.
const MAX_CHANGED: usize = 64;

/// Wakes the poll task (a content comparison finished, an operation started).
pub type Wake = UnboundedSender<()>;

pub struct Operations {
    platform: &'static dyn Platform,
    case: PathCase,
    pub tasks: Vec<Task>,
    next_id: u64,
    /// Undo entries of finished operations with the window that started them, whether the window selects their
    /// results (not for plugins' operations: `OPF_SELECT` decides there) and the operation's id.
    undo: Vec<(String, UndoEntry, bool, u64)>,
    /// (from, to) of moved items: folder colors follow them.
    pub moved: Vec<(PathBuf, PathBuf)>,
    /// Bumped whenever an operation finishes (search results check their hits then).
    pub finished: u64,
    /// Folders changed by finished operations, with the `finished` count after each (the newest few).
    pub changed: Vec<(u64, PathBuf)>,
    /// The overall progress bar's shown value.
    pub total_glide: Glide,
    /// Operations of plugins that ended, taken by [`crate::plugins::events::operations_ended`].
    pub plugin_results: Vec<PluginResult>,
    /// Progress events for the plugins that own running operations (plugin id, event), taken there too.
    pub plugin_progress: Vec<(String, filemar_plugin_host::client::Event)>,
    /// Operations refused before they started, as (window, message) for the window's status bar.
    refused: Vec<(String, String)>,
    /// The window whose cards are under the pointer: its finished cards stay until the pointer leaves.
    hover: Option<String>,
    wake: Wake,
    /// Taken by the poll task when it starts.
    wake_rx: Option<UnboundedReceiver<()>>,
}

impl Global for Operations {}

/// Makes sure the global and its poll task exist (called by every window when it opens).
pub fn init(cx: &mut App) {
    if cx.has_global::<Operations>() {
        return;
    }
    let platform = crate::shared::Shared::get(cx).platform;
    let (wake, rx) = unbounded();
    cx.set_global(Operations {
        platform,
        case: platform.path_case(),
        tasks: Vec::new(),
        next_id: 1,
        undo: Vec::new(),
        moved: Vec::new(),
        finished: 0,
        changed: Vec::new(),
        total_glide: Glide::default(),
        plugin_results: Vec::new(),
        plugin_progress: Vec::new(),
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
            cx.update(crate::plugins::events::operations_ended);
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
pub fn start(kind: OpKind, sources: Vec<PathBuf>, target: Option<PathBuf>, origin: &str, cx: &mut App) {
    start_job(JobSpec::Transfer { kind, sources, target }, ConflictPolicy::Ask, origin, None, cx);
}

/// Starts `spec` on the undo stack of window `origin`; `conflict` answers its conflicts. With an `owner`, that
/// plugin hears the progress and the result.
pub fn start_job(spec: JobSpec, conflict: ConflictPolicy, origin: &str, owner: Option<PluginOwner>, cx: &mut App) {
    init(cx);
    cx.update_global::<Operations, _>(|ops, _| ops.start(spec, conflict, origin, owner));
}

impl Operations {
    pub fn get(cx: &App) -> &Operations {
        cx.global::<Operations>()
    }

    fn start(&mut self, spec: JobSpec, conflict: ConflictPolicy, origin: &str, owner: Option<PluginOwner>) {
        if spec.is_empty() {
            // Nothing to do; a plugin still hears the end.
            if let Some(owner) = owner {
                let result = filemar_plugin_api::abi::RESULT_OK;
                self.plugin_results.push(PluginResult { owner, result, text: String::new(), paths: Vec::new() });
                let _ = self.wake.unbounded_send(());
            }
            return;
        }
        // A folder into itself is refused before anything happens (the job would only collect errors).
        if let Some(source) = spec.folder_into_itself(self.case) {
            let name = source.file_name().map_or_else(|| source.to_string_lossy(), |n| n.to_string_lossy());
            let text = tf!("“{}” cannot be copied or moved into itself", name);
            match owner {
                Some(owner) => self.plugin_results.push(PluginResult::failed(owner, text)),
                None => self.refused.push((origin.to_owned(), text)),
            }
            let _ = self.wake.unbounded_send(());
            return;
        }
        let (conflicts, receiver) = match conflict {
            ConflictPolicy::Ask => {
                let (handler, receiver) = file_ops::channel_handler();
                (handler, Some(receiver))
            }
            ConflictPolicy::Fixed(resolution) => {
                (std::sync::Arc::new(FixedDecision(resolution)) as std::sync::Arc<_>, None)
            }
        };
        let (trash, files) = (self.platform.trash(), self.platform.files());
        let (nodes, names) =
            (std::sync::Arc::new(crate::plugins::vfs::transfers::PluginNodes), self.platform.name_rules());
        let ctx = OpContext { case: self.case, trash, files, conflicts, nodes, names };
        let text = spec.text(self.platform.capabilities().trash_name);
        let job = match spec.start(conflict, ctx, self.platform) {
            Ok(job) => job,
            Err(e) => {
                if let Some(owner) = owner {
                    self.plugin_results.push(PluginResult::failed(owner, e.to_string()));
                    let _ = self.wake.unbounded_send(());
                }
                return;
            }
        };
        let wake = self.wake.clone();
        job.on_end(move || {
            let _ = wake.unbounded_send(());
        });
        if self.active_count() == 0 {
            self.total_glide.reset();
        }
        let mut task = Task::new(self.next_id, origin.to_owned(), text, job, receiver);
        task.owner = owner;
        self.tasks.push(task);
        self.next_id += 1;
        let _ = self.wake.unbounded_send(());
    }

    pub fn wake(&self) -> &Wake {
        &self.wake
    }

    /// Something to poll: an operation runs or a content comparison is pending.
    fn busy(&self) -> bool {
        self.tasks.iter().any(|t| !t.is_finished() || t.conflict.as_ref().is_some_and(|c| c.is_comparing()))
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

    /// Takes progress, conflicts and outcomes of the running operations; true when one has just ended.
    fn poll(&mut self) -> bool {
        let now = Instant::now();
        let mut ended = false;
        for task in &mut self.tasks {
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
                if let Some(owner) = task.owner.clone() {
                    let result = PluginResult::of(owner, outcome, &task.errors_text, task.undo.as_ref());
                    self.plugin_results.push(result);
                }
                if let Some(entry) = task.undo.take() {
                    self.undo.push((task.origin.clone(), entry, task.owner.is_none(), task.id));
                }
                continue;
            }
            if let Some(progress) = task.plugin_progress(now) {
                self.plugin_progress.push(progress);
            }
            if !task.is_finished() && !task.auto_shown && now.duration_since(task.started) >= AUTO_SHOW_AFTER {
                task.auto_shown = true;
                if task.card.is_none() {
                    task.wants_card.get_or_insert(now);
                }
            }
        }
        let fraction = self.fraction();
        self.total_glide.set(fraction, now);
        ended
    }

    /// Messages of operations `window` started that were refused before they began.
    pub fn take_refused(&mut self, window: &str) -> Vec<String> {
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

    pub fn has_refused_for(&self, window: &str) -> bool {
        self.refused.iter().any(|(origin, _)| origin == window)
    }

    /// Whether `window` has undo entries waiting ([`Operations::take_undo`]).
    pub fn has_undo_for(&self, window: &str) -> bool {
        self.undo.iter().any(|(origin, ..)| origin == window)
    }

    /// Undo entries of operations started by `window`, with whether the window selects their results and the
    /// operation's id.
    pub fn take_undo(&mut self, window: &str) -> Vec<(UndoEntry, bool, u64)> {
        let mut taken = Vec::new();
        self.undo.retain(|(origin, entry, select, id)| {
            if origin == window {
                taken.push((entry.clone(), *select, *id));
                false
            } else {
                true
            }
        });
        taken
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

    /// One line for the status bar.
    pub fn summary(&self) -> String {
        let active = self.active_count();
        let percent = (self.fraction() * 100.0).floor() as u32;
        if self.any_conflict() {
            return t("Waiting for your decision").to_owned();
        }
        match active {
            0 => match self.error_count() {
                0 if self.tasks.is_empty() => t("No file operations").to_owned(),
                0 => t("All file operations are done").to_owned(),
                n => filemar_core::tn!(
                    "File operations finished with {} error",
                    "File operations finished with {} errors",
                    n
                ),
            },
            1 => {
                let task = self.active().next().map_or("", Task::title);
                format!("{task} · {percent} %")
            }
            n => tf!("{} operations · {} %", n, percent),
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

    /// Operations that Pause all acts on: running and not waiting for a decision.
    fn pausable(&self) -> impl Iterator<Item = &Task> {
        self.active().filter(|t| t.conflict.is_none())
    }

    /// Whether Pause all has anything to act on.
    pub fn any_pausable(&self) -> bool {
        self.pausable().next().is_some()
    }

    pub fn all_paused(&self) -> bool {
        self.pausable().all(Task::is_paused)
    }

    pub fn pause_or_resume_all(&mut self) {
        let all_paused = self.all_paused();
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

    /// Cancels operation `id` of `plugin`; false when it is not running (ended, or not the plugin's).
    pub fn cancel_plugin(&mut self, plugin: &str, id: u64) -> bool {
        let task = self
            .tasks
            .iter_mut()
            .find(|t| !t.is_finished() && t.owner.as_ref().is_some_and(|o| o.plugin == plugin && o.id == id));
        task.map(Task::cancel).is_some()
    }

    pub fn task_mut(&mut self, id: u64) -> Option<&mut Task> {
        self.tasks.iter_mut().find(|t| t.id == id)
    }
}

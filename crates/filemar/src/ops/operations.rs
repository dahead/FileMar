//! The operations of the whole process as one GPUI global: it starts them (at once, or into the queue), polls them,
//! decides the queue again whenever something changes, and routes to its parts: the operations ([`TaskList`]), the
//! finished ones the jobs view lists ([`OpHistory`]) and what they leave for the windows ([`Handover`]).

use super::handover::Handover;
use super::history::OpHistory;
use super::poll::Wake;
use super::queue::Waiting;
use super::task_list::TaskList;
use super::{JobSpec, Task};
use filemar_core::session::WindowId;
use filemar_core::step::Step;
use filemar_fs::path::PathCase;
use filemar_fs::transfer::{self, ConflictPolicy, FixedDecision, OpContext, QueueEntry, Verdict};
use filemar_i18n::tf;
use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use gpui::{App, Global};
use std::path::PathBuf;
use std::time::Instant;

pub(crate) struct Operations {
    case: PathCase,
    tasks: TaskList,
    /// Finished operations whose card is gone, newest first (the jobs view lists them).
    history: OpHistory,
    handover: Handover,
    next_id: u64,
    /// The window whose cards are under the pointer: its finished cards stay until the pointer leaves.
    hover: Option<WindowId>,
    wake: Wake,
}

impl Global for Operations {}

/// Starts `spec`'s worker; its end wakes the poll task.
fn spawn(wake: &Wake, spec: JobSpec, ctx: OpContext) -> std::io::Result<filemar_core::job::Job> {
    let job = spec.start(ctx)?;
    let wake = wake.clone();
    job.on_end(move || {
        let _ = wake.unbounded_send(());
    });
    Ok(job)
}

impl Operations {
    /// No operations yet, and the receiving end of [`Operations::wake`] for the poll task.
    pub(super) fn new(case: PathCase) -> (Self, UnboundedReceiver<()>) {
        let (wake, rx) = unbounded();
        let ops = Operations {
            case,
            tasks: TaskList::default(),
            history: OpHistory::default(),
            handover: Handover::default(),
            next_id: 1,
            hover: None,
            wake,
        };
        (ops, rx)
    }

    pub(crate) fn get(cx: &App) -> &Operations {
        cx.global::<Operations>()
    }

    pub(crate) fn tasks(&self) -> &TaskList {
        &self.tasks
    }

    pub(super) fn tasks_mut(&mut self) -> &mut TaskList {
        &mut self.tasks
    }

    pub(crate) fn history(&self) -> &OpHistory {
        &self.history
    }

    pub(crate) fn handover(&self) -> &Handover {
        &self.handover
    }

    /// What finished operations left for the windows, to take from.
    pub(crate) fn handover_mut(&mut self) -> &mut Handover {
        &mut self.handover
    }

    pub(crate) fn wake(&self) -> &Wake {
        &self.wake
    }

    /// `mounts`: mount points of the drives, longest first (the job's drives are found among them).
    pub(super) fn start(&mut self, spec: JobSpec, conflict: ConflictPolicy, origin: &WindowId, mounts: &[PathBuf]) {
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
        if task.text().kind.queues(task.drives()) {
            *task.waiting_mut() = Some(Waiting::new(spec, ctx));
        } else {
            match spawn(&self.wake, spec, ctx) {
                Ok(job) => task.launch(Ok(job)),
                // Reported like a refused operation: in the window's status bar (a release build has no console).
                Err(e) => return self.refuse(origin, tf!("ops.cannot_start_operation", e)),
            }
        }
        self.tasks.push(task);
        self.next_id += 1;
        self.schedule();
        let _ = self.wake.unbounded_send(());
    }

    /// Tells window `origin` in its status bar that an operation did not start.
    pub(super) fn refuse(&mut self, origin: &WindowId, text: String) {
        self.handover.refuse(origin, text);
        let _ = self.wake.unbounded_send(());
    }

    /// Takes progress, conflicts and outcomes of the running operations; true when one has just ended.
    pub(super) fn poll(&mut self) -> bool {
        let now = Instant::now();
        let queued = self.tasks.iter().any(Task::is_waiting);
        let ended = self.tasks.poll(now, &mut self.handover);
        // A job ended or a count came back: the queue decides again.
        if queued {
            self.schedule();
        }
        self.tasks.update_total(now);
        ended
    }

    /// Starts every waiting job whose turn it is (or that is small), and notes what the others wait for.
    fn schedule(&mut self) {
        let small: Vec<bool> = self.tasks.iter().map(|t| t.waiting().is_some_and(Waiting::starts_at_once)).collect();
        let verdicts = {
            let states: Vec<_> = self.tasks.iter().map(Task::queue_state).collect();
            let entries: Vec<QueueEntry> =
                self.tasks.iter().zip(&states).map(|(t, &state)| QueueEntry { state, drives: t.drives() }).collect();
            transfer::plan_queue(&entries)
        };
        let ids: Vec<u64> = self.tasks.iter().map(Task::id).collect();
        for (i, verdict) in verdicts.into_iter().enumerate() {
            match verdict {
                Some(Verdict::Start) => self.launch(ids[i]),
                Some(Verdict::Behind(_)) if small[i] => self.launch(ids[i]),
                Some(Verdict::Behind(j)) => {
                    let task = self.tasks.iter_mut().find(|t| t.id() == ids[i]);
                    if let Some(w) = task.and_then(|t| t.waiting_mut().as_mut()) {
                        w.wait_behind(ids[j], &self.wake);
                    }
                }
                None => {}
            }
        }
    }

    /// Starts the job of the waiting task `id` now.
    fn launch(&mut self, id: u64) {
        let Some(task) = self.tasks.iter_mut().find(|t| t.id() == id) else { return };
        let Some(waiting) = task.waiting_mut().take() else { return };
        let (spec, ctx) = waiting.into_job();
        task.launch(spawn(&self.wake, spec, ctx));
    }

    /// Pause / Resume of task `id` (a waiting one is held or let go).
    pub(crate) fn toggle_pause(&mut self, id: u64) {
        if let Some(task) = self.tasks.iter_mut().find(|t| t.id() == id) {
            task.toggle_pause();
        }
        self.schedule();
        let _ = self.wake.unbounded_send(());
    }

    /// Cancel of task `id`.
    pub(crate) fn cancel(&mut self, id: u64) {
        if let Some(task) = self.tasks.iter_mut().find(|t| t.id() == id) {
            task.cancel();
        }
        let _ = self.wake.unbounded_send(());
    }

    /// "Start now": the waiting task `id` starts without waiting for its drives.
    pub(crate) fn start_now(&mut self, id: u64) {
        if self.tasks.find(id).is_some() {
            self.launch(id);
            self.schedule();
            let _ = self.wake.unbounded_send(());
        }
    }

    /// Moves the waiting task `id` before the waiting task in front of it (previous) or after the one behind it
    /// (next).
    pub(crate) fn move_waiting(&mut self, id: u64, step: Step) {
        if self.tasks.move_waiting(id, step) {
            self.schedule();
        }
    }

    /// Pause all / Resume all (waiting jobs are held / let go as well).
    pub(crate) fn pause_or_resume_all(&mut self) {
        let all_paused = self.tasks.all_paused();
        for t in self.tasks.iter_mut().filter(|t| !t.is_finished()) {
            if t.is_paused() == all_paused && (all_paused || t.conflicts().pending().is_none()) {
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
        self.tasks.retire(Task::is_finished, &mut self.history);
    }

    /// "Remove finished" of the jobs view: finished operations and the records go.
    pub(crate) fn clear_finished(&mut self) {
        self.tasks.retire(Task::is_finished, &mut self.history);
        self.history.clear();
    }

    /// `window` shows the cards of its operations that take long, wait for a decision or failed (and of other
    /// windows' operations nobody took). True when one of them waits for a decision.
    pub(crate) fn claim_cards(&mut self, window: &WindowId) -> bool {
        self.tasks.claim_cards(window)
    }

    /// ✕ on a card: a running operation goes on without its card, a finished one is removed.
    pub(crate) fn hide(&mut self, id: u64) {
        if let Some(task) = self.tasks.iter_mut().find(|t| t.id() == id) {
            task.card_mut().hide();
        }
        self.tasks.retire(|t| t.id() == id && t.is_finished(), &mut self.history);
    }

    /// ✕ on the summary card: every card of `window` goes, the operations go on. Returns how many of them still run.
    pub(crate) fn hide_all(&mut self, window: &WindowId) -> usize {
        let finished_here = |t: &Task| t.card().is_in(window) && t.is_finished() && t.error_count() == 0;
        self.tasks.retire(finished_here, &mut self.history);
        self.tasks.hide_cards_of(window)
    }

    /// Every operation that waits for the user shows its card in the next window that looks (its own may be gone).
    pub(crate) fn want_stalled_cards(&mut self) {
        self.tasks.want_stalled_cards();
    }

    /// `window` closed: its cards go (finished operations expire and reach the history, running ones go on without
    /// a card), its undo entries and refused messages go with its undo stack, and the operations it started that still
    /// run belong to no window, so their undo entries are not kept for a window that never takes them.
    pub(crate) fn window_closed(&mut self, window: &WindowId) {
        self.tasks.window_closed(window);
        self.handover.window_closed(window);
        if self.hover.as_ref() == Some(window) {
            self.hover = None;
        }
    }

    /// The pointer entered (`true`) or left the cards of `window`.
    pub(crate) fn set_hover(&mut self, window: &WindowId, hovered: bool) {
        if hovered {
            self.hover = Some(window.clone());
        } else if self.hover.as_ref() == Some(window) {
            self.hover = None;
        }
    }

    /// Whether [`Operations::expire`] would remove anything.
    pub(crate) fn expiring(&self, auto_hide: bool, now: Instant) -> bool {
        !self.tasks.expired(auto_hide, now, self.hover.as_ref()).is_empty()
    }

    /// Removes the finished operations without errors whose card time is up (`TaskList::expired`).
    pub(crate) fn expire(&mut self, auto_hide: bool, now: Instant) {
        let gone = self.tasks.expired(auto_hide, now, self.hover.as_ref());
        self.tasks.retire(|t| gone.contains(&t.id()), &mut self.history);
    }
}

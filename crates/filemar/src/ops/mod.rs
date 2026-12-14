//! Background file operations of the whole process (copy, move, delete, move to trash, and the other jobs of
//! [`JobSpec`]: archives, links, new items, renames), as a GPUI global: started by any window ([`transfer`],
//! [`remove`], [`start_job`]), each shown as a card at the bottom of one window's file list ([`card`], [`Task::card`]) and
//! summarized in every window's status bar. Each operation runs on its own thread (`filemar_fs::transfer`); one
//! foreground task polls their progress while something runs and sleeps otherwise (workers wake it through
//! `poll::Wake`, and every job when it ends, so a finished job is reported at once and not with the next poll). Windows
//! observe the global; finished operations hand their undo entry to the window that started them
//! (`Handover::take_undo`). A card appears once its operation runs longer than 1.5 s, waits in the queue,
//! waits for a decision or ends with failed items; a finished card without errors goes away by itself after 5 s.
//! Long jobs on the same drive run one after another ([`queue`]).

pub(crate) mod card;
pub(crate) mod clip;
pub(crate) mod conflict;
pub(crate) mod error_lines;
mod handover;
pub(crate) use handover::FinishSeq;
use handover::Refusal;
pub(crate) mod history;
pub(crate) mod look;
mod operations;
mod poll;
pub(crate) mod progress;
mod queue;
pub(crate) mod rename;
mod spec;
mod task;
mod task_card;
mod task_conflicts;
mod task_list;
mod task_progress;
mod trash_jobs;

use crate::app_state::settings_store::SettingsStore;
use filemar_core::session::WindowId;
use filemar_fs::path::ItemPath;
use filemar_fs::transfer::JobId;
pub(crate) use operations::Operations;
use poll::POLL_INTERVAL;
pub(crate) use spec::{JobBody, JobSpec, SearchJob, SearchWork};
pub(crate) use task::{Ending, Task, TaskPhase};
use task_list::DONE_SHOWN;
pub(crate) use task_list::TaskList;

use filemar_fs::transfer::{ConflictPolicy, Removal, TransferMode};
use futures::StreamExt as _;
use gpui::{App, BorrowAppContext as _};
use std::path::PathBuf;
use std::time::Instant;

/// Runs `f` on task `id` of the global (a button of its card was pressed).
fn with_task(id: JobId, cx: &mut App, f: impl FnOnce(&mut Task)) {
    cx.update_global::<Operations, _>(|ops, _| {
        if let Some(task) = ops.tasks_mut().iter_mut().find(|t| t.id() == id) {
            f(task);
        }
    });
}

/// Makes the global and its poll task; called once by the start.
pub(crate) fn install(cx: &mut App) {
    let (ops, mut rx) = Operations::new(filemar_platform::current().path_case());
    cx.set_global(ops);
    cx.spawn(async move |cx| {
        loop {
            // Read only: updating the global would tell every window (and redraw them) for nothing.
            let busy = cx.read_global::<Operations, _>(|ops, _| ops.tasks().busy());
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

/// Removes the finished cards without errors whose time is up (`Operations::expire`).
pub(crate) fn expire(cx: &mut App) {
    let auto_hide = SettingsStore::read(cx).windows.ops_panel_auto_close;
    if Operations::get(cx).expiring(auto_hide, Instant::now()) {
        cx.update_global::<Operations, _>(|ops, _| ops.expire(auto_hide, Instant::now()));
    }
}

/// Copies or moves (`mode`) `sources` into `target` for the window with session id `origin`; the user decides its
/// conflicts.
pub(crate) fn transfer(mode: TransferMode, sources: Vec<ItemPath>, target: ItemPath, origin: &WindowId, cx: &mut App) {
    transfer_with(mode, sources, target, ConflictPolicy::Ask, origin, cx);
}

/// [`transfer`] with `conflict` answering its conflicts.
pub(crate) fn transfer_with(
    mode: TransferMode,
    sources: Vec<ItemPath>,
    target: ItemPath,
    conflict: ConflictPolicy,
    origin: &WindowId,
    cx: &mut App,
) {
    if !sources.is_empty() {
        start_job(JobSpec::transfer(mode, sources, target), conflict, origin, cx);
    }
}

/// Trashes or deletes (`removal`) `sources` for window `origin`.
pub(crate) fn remove(removal: Removal, sources: Vec<ItemPath>, origin: &WindowId, cx: &mut App) {
    if !sources.is_empty() {
        start_job(JobSpec::remove(removal, sources), ConflictPolicy::Ask, origin, cx);
    }
}

/// `paths` (items of a list, the clipboard, a drag) as items on this computer or on a server; when one is neither,
/// the operation is refused before anything happens and window `origin` says so.
pub(crate) fn items_or_refuse(paths: &[PathBuf], origin: &WindowId, cx: &mut App) -> Option<Vec<ItemPath>> {
    let items: Option<Vec<ItemPath>> = paths.iter().map(|p| crate::archive::item_path(p)).collect();
    if items.is_none() {
        cx.update_global::<Operations, _>(|ops, _| ops.refuse(origin, Refusal::NotHere));
    }
    items
}

/// Starts `spec` on the undo stack of window `origin`; `conflict` answers its conflicts.
pub(crate) fn start_job(spec: JobSpec, conflict: ConflictPolicy, origin: &WindowId, cx: &mut App) {
    let mounts = crate::app_state::discovery::current_mounts(cx);
    cx.update_global::<Operations, _>(|ops, _| ops.start(spec, conflict, origin, &mounts));
}

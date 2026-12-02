//! The one place the app starts threads. One-off background work: a named thread runs the work and its result comes
//! back to the UI thread ([`run`], [`run_in`], [`run_app`]) or goes its own way ([`spawn`], [`start`]). Long-lived
//! service threads (savers, watchers, monitors, a shell's I/O) start with [`service`]. Streams of results use the
//! list's `Async` pump. Blocking calls never go to GPUI's background executor, which GPUI shares with its own work.
//! Every thread has the default stack size and priority.
//!
//! Every start has a consequence when the thread cannot start: a user's action goes through [`spawn`] (the user is
//! told), background work the user would not miss through [`detach`] (logged). [`start`] and [`service`] are only
//! for callers that need the `JoinHandle` or handle the error themselves; their result is never thrown away.
//!
//! Blocking work started on every navigation (reading a folder, free space, stats) goes through [`Lanes`]: one lane
//! per drive, so a drive that hangs holds up only its own lane and no threads pile up behind it.

mod lanes;

pub use lanes::{LaneJob, LaneTask, Lanes};

use futures::channel::oneshot;
use gpui::{App, Context, Window};
use std::sync::Arc;

/// Repaints every window; callable from any thread (workers call it after publishing new state).
pub type Repaint = Arc<dyn Fn() + Send + Sync>;

/// Starts `work` on a thread named `name`. A thread that cannot start is told; its receiver then ends at once.
fn start_for_result<T: Send + 'static>(name: &str, work: impl FnOnce() -> T + Send + 'static) -> oneshot::Receiver<T> {
    let (tx, rx) = oneshot::channel();
    spawn(name, move || {
        let _ = tx.send(work());
    });
    rx
}

/// Runs `work` on a thread and hands its result to `done` on the UI thread while the entity lives. `None`: the
/// thread could not start or ended without a result (a panic).
pub fn run<E: 'static, T: Send + 'static>(
    cx: &mut Context<E>,
    name: &str,
    work: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(&mut E, Option<T>, &mut Context<E>) + 'static,
) {
    let rx = start_for_result(name, work);
    cx.spawn(async move |this, cx| {
        let result = rx.await.ok();
        let _ = this.update(cx, |this, cx| done(this, result, cx));
    })
    .detach();
}

/// [`run`] for a `done` that needs the window.
pub fn run_in<E: 'static, T: Send + 'static>(
    window: &Window,
    cx: &mut Context<E>,
    name: &str,
    work: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(&mut E, Option<T>, &mut Window, &mut Context<E>) + 'static,
) {
    let rx = start_for_result(name, work);
    cx.spawn_in(window, async move |this, cx| {
        let result = rx.await.ok();
        let _ = this.update_in(cx, |this, window, cx| done(this, result, window, cx));
    })
    .detach();
}

/// [`run`] for code without an entity.
pub fn run_app<T: Send + 'static>(
    cx: &mut App,
    name: &str,
    work: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(Option<T>, &mut App) + 'static,
) {
    let rx = start_for_result(name, work);
    cx.spawn(async move |cx| {
        let result = rx.await.ok();
        cx.update(|cx| done(result, cx));
    })
    .detach();
}

/// Runs `job` on a thread named `name` whose results go their own way (a dialog's message channel). A thread that
/// cannot start is told to the user and logged; returns whether it started.
pub fn spawn(name: &str, job: impl FnOnce() + Send + 'static) -> bool {
    match start(name, job) {
        Ok(_) => true,
        Err(e) => {
            crate::notice::error(filemar_i18n::tf!("common.did_not_work", e));
            crate::trace::log(&format!("filemar: cannot start the {name} thread"));
            false
        }
    }
}

/// Runs `job` on a thread named `name` for background work whose failure a message would only disturb (a value
/// that stays missing or stale, a cleanup that is skipped): a thread that cannot start is only logged; returns
/// whether it started.
pub fn detach(name: &str, job: impl FnOnce() + Send + 'static) -> bool {
    match start(name, job) {
        Ok(_) => true,
        Err(e) => {
            crate::trace::log(&format!("filemar: cannot start the {name} thread: {e}"));
            false
        }
    }
}

/// Starts `job` on a thread named `name` and hands back its handle, or why it could not start: the caller decides
/// what that means (some report it, some go on without the thread).
pub fn start<T: Send + 'static>(
    name: impl Into<String>,
    job: impl FnOnce() -> T + Send + 'static,
) -> std::io::Result<std::thread::JoinHandle<T>> {
    let name = name.into();
    // Counted from here to the end of the thread (or at once, when it cannot start).
    let count = crate::trace::worker_running(&name);
    std::thread::Builder::new().name(name).spawn(move || {
        let _count = count;
        job()
    })
}

/// Starts a long-lived service thread named `name` (it lives as long as its owner: a saver, a watcher, a monitor, a
/// shell's input and output); like [`start`], the caller decides what a failure means.
pub fn service<T: Send + 'static>(
    name: impl Into<String>,
    job: impl FnOnce() -> T + Send + 'static,
) -> std::io::Result<std::thread::JoinHandle<T>> {
    start(name, job)
}

/// A [`Repaint`] for workers: wakes a foreground task that refreshes every window (several wake-ups that pile up
/// are merged into one refresh).
pub fn repaint_waker(cx: &mut App) -> Repaint {
    use futures::StreamExt as _;
    let (tx, mut rx) = futures::channel::mpsc::unbounded::<()>();
    cx.spawn(async move |cx| {
        while rx.next().await.is_some() {
            while rx.try_recv().is_ok() {}
            cx.update(|cx| cx.refresh_windows());
        }
    })
    .detach();
    Arc::new(move || {
        let _ = tx.unbounded_send(());
    })
}

//! One-off background work: a named thread runs the work and its result comes back to the UI thread. Streams of
//! results use the list's `Async` pump instead. Blocking calls never go to GPUI's background executor, which GPUI
//! shares with its own work.

use futures::channel::oneshot;
use gpui::{App, Context, Window};

/// Starts `work` on a thread named `name`. A thread that cannot start is logged; its receiver then ends at once.
fn start<T: Send + 'static>(name: &str, work: impl FnOnce() -> T + Send + 'static) -> oneshot::Receiver<T> {
    let (tx, rx) = oneshot::channel();
    let started = std::thread::Builder::new().name(name.into()).spawn(move || {
        let _ = tx.send(work());
    });
    if let Err(e) = started {
        eprintln!("filemar: cannot start the {name} thread: {e}");
    }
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
    let rx = start(name, work);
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
    let rx = start(name, work);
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
    let rx = start(name, work);
    cx.spawn(async move |cx| {
        let result = rx.await.ok();
        cx.update(|cx| done(result, cx));
    })
    .detach();
}

/// Runs `job` on a thread named `name` whose results go their own way (a dialog's message channel). A thread that
/// cannot start is told to the user; returns whether it started.
pub fn spawn(name: &str, job: impl FnOnce() + Send + 'static) -> bool {
    match std::thread::Builder::new().name(name.into()).spawn(job) {
        Ok(_) => true,
        Err(e) => {
            crate::notice::error(filemar_core::tf!("common.did_not_work", e));
            eprintln!("filemar: cannot start the {name} thread");
            false
        }
    }
}

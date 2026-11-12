//! Self-test and benchmark mode: `FILEMAR_BENCH=<log file>` measures the start, a folder with 100,000 files (new
//! tab, from the tab's folder cache), sorting, filtering, frame times and memory (with the 100 MB budget) in the
//! first window, appends the results to the log and quits without saving settings or session. The folder is
//! `FILEMAR_BENCH_DIR` or `<temp>/filemar-bench-100k` (created once, not timed). `FILEMAR_BENCH_ONLY=sort,zoom,…`
//! runs only those groups ([`scenarios::NAMES`]), functional self-tests only when named. See `docs/bench-mode.md`.
//!
//! The self-test drives the app from a foreground task: it awaits each painted frame of the measured window
//! ([`frame`]), runs the next step ([`measure`]) with the window's `Root` and the globals, and asks for the next
//! frame. Actions are timed as their own run time plus the work of the frame that shows the result.

mod check;
mod checks;
mod env;
mod folder;
pub mod frame;
mod log;
mod measure;
mod memory;
mod plugin_setup;
mod scenarios;

pub(crate) use log::exited;
pub(crate) use plugin_setup::{install as install_plugins, wanted as with_plugins};

use crate::app::Root;
use frame::Frame;
use futures::StreamExt as _;
use futures::channel::mpsc::UnboundedReceiver;
use gpui::{App, AppContext as _, AsyncApp, WindowHandle};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// A frame that does not come within this time is replaced by a check without one (hidden window, nothing dirty).
const FRAME_WAIT: Duration = Duration::from_millis(500);

pub fn log_path() -> Option<PathBuf> {
    std::env::var_os("FILEMAR_BENCH").filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Starts the self-test once the first windows are opened; `launched` is the start of `main`.
pub fn start(log: PathBuf, launched: Instant, cx: &mut App) {
    let frames = frame::install();
    let bench = measure::Bench::new(log, launched);
    cx.spawn(async move |cx| drive(bench, frames, cx).await).detach();
}

async fn drive(mut bench: measure::Bench, mut frames: UnboundedReceiver<Frame>, cx: &mut AsyncApp) {
    // The measured window: the one that paints first.
    let first = frames.next().await;
    let Some(first) = first else { return };
    let win = cx.update(|cx| {
        cx.windows().into_iter().find(|w| w.window_id() == first.window).and_then(|w| w.downcast::<Root>())
    });
    let Some(win) = win else { return };
    let mut frame = Some(first);
    loop {
        let now = match frame.take() {
            Some(f) => f,
            None => next_frame(&mut frames, win, cx).await,
        };
        if !cx.update(|cx| bench.after_frame(now, win, cx)) {
            return;
        }
        let list_only = bench.list_only();
        cx.update(|cx| {
            let _ = cx.update_window(win.into(), |root, window, cx| match root.downcast::<Root>() {
                Ok(root) if list_only => match root.read(cx).active_list() {
                    Some(list) => list.update(cx, |_, cx| cx.notify()),
                    None => window.refresh(),
                },
                _ => window.refresh(),
            });
        });
    }
}

/// The next painted frame of `win` (the newest one when several queued up); without one within [`FRAME_WAIT`] a
/// stand-in that reads the list's state directly.
async fn next_frame(frames: &mut UnboundedReceiver<Frame>, win: WindowHandle<Root>, cx: &mut AsyncApp) -> Frame {
    let id = win.window_id();
    let deadline = Instant::now() + FRAME_WAIT;
    let mut got = None;
    while got.is_none() {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let timer = cx.background_executor().timer(left);
        match futures::future::select(frames.next(), timer).await {
            futures::future::Either::Left((Some(f), _)) if f.window == id => got = Some(f),
            futures::future::Either::Left((Some(_), _)) => {}
            futures::future::Either::Left((None, _)) | futures::future::Either::Right(_) => break,
        }
    }
    while let Ok(f) = frames.try_recv() {
        if f.window == id {
            got = Some(f);
        }
    }
    got.unwrap_or_else(|| Frame {
        window: id,
        work_ms: 0.0,
        painted: Instant::now(),
        list: cx.update(|cx| win.read(cx).ok().and_then(|r| r.bench_list_state(cx))),
    })
}

fn ms_since(t0: Instant) -> f64 {
    t0.elapsed().as_secs_f64() * 1000.0
}

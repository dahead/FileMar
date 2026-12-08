//! Diagnostics: the app's log and the timing of start and exit. [`log`] is the one place the app writes to the
//! console (a debug build's; a release build on Windows has none), and the platform layer's diagnostics come here
//! too ([`PlatformLog`]). `FILEMAR_TRACE=<log>` writes a time stamp (ms since the process started) for each step of
//! startup and exit, and every logged line. Exiting hides the windows at once and runs a watchdog: after 4 s the
//! process ends anyway; exits slower than a second are logged with their steps to `exit.log` in the local data
//! folder. The worker threads are counted by name ([`worker_running`]); the exit writes the counts to the trace
//! log, so a test with a drive that hangs shows whether the threads stayed bounded.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

struct Trace {
    start: Instant,
    file: Option<Mutex<std::fs::File>>,
}

// Set once by `init` (first thing in `main`); process-wide because every thread writes to the trace.
static TRACE: OnceLock<Trace> = OnceLock::new();

/// Call once, first thing in `main`, with the process start.
pub fn init(launched: Instant) {
    let file = std::env::var_os("FILEMAR_TRACE")
        .filter(|p| !p.is_empty())
        .and_then(|p| std::fs::File::create(p).ok())
        .map(Mutex::new);
    let _ = TRACE.set(Trace { start: launched, file });
}

fn since_start() -> f64 {
    TRACE.get().map_or(0.0, |t| t.start.elapsed().as_secs_f64() * 1000.0)
}

/// Records step `what` in the trace log (nothing without `FILEMAR_TRACE`).
pub fn mark(what: &str) {
    let Some(file) = TRACE.get().and_then(|t| t.file.as_ref()) else { return };
    let line = format!("{:>10.1} ms  {what}\n", since_start());
    if let Ok(mut f) = file.lock() {
        let _ = f.write_all(line.as_bytes());
    }
}

/// The worker threads by name: how many run now, and the most that ran at once. Process-wide because every thread
/// start counts here (`worker::start`), on any thread.
static WORKERS: Mutex<BTreeMap<String, (usize, usize)>> = Mutex::new(BTreeMap::new());

fn workers() -> std::sync::MutexGuard<'static, BTreeMap<String, (usize, usize)>> {
    WORKERS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Counts a worker thread named `name` as running until the returned guard drops (it goes into the thread).
pub fn worker_running(name: &str) -> WorkerCount {
    let mut workers = workers();
    let (now, peak) = workers.entry(name.to_owned()).or_default();
    *now += 1;
    *peak = (*peak).max(*now);
    WorkerCount(name.to_owned())
}

/// A running worker thread, counted while it lives ([`worker_running`]).
pub struct WorkerCount(String);

impl Drop for WorkerCount {
    fn drop(&mut self) {
        if let Some((now, _)) = workers().get_mut(&self.0) {
            *now = now.saturating_sub(1);
        }
    }
}

/// The worker threads by name as one line: running now and the most at once ("list-folder 1/3").
fn worker_counts() -> String {
    let workers = workers();
    let counts: Vec<String> = workers.iter().map(|(name, (now, peak))| format!("{name} {now}/{peak}")).collect();
    format!("worker threads running/peak: {}", counts.join(", "))
}

/// Logs `text`: what went wrong where no user can act on it, or what the user was told as well (a notice). To the
/// console and, with `FILEMAR_TRACE`, the trace log.
pub fn log(text: &str) {
    eprintln!("{text}");
    mark(text);
}

/// The platform layer's diagnostics go to [`log`] (installed at the start).
pub struct PlatformLog;

impl filemar_platform::DiagnosticSink for PlatformLog {
    fn write(&self, text: &str) {
        log(text);
    }
}

/// Records what reading the stored file `file` had to leave out and where the file as it was is kept
/// (`<file>.bad`), or that no copy could be made (nothing when it was read cleanly).
pub fn load_report(file: filemar_core::store::StoredFile, report: &filemar_core::store::Report) {
    use filemar_core::store::{FieldPath, LoadState};
    let what = file.log_name();
    let kept = || match &report.copy {
        Some(copy) => format!("kept as {}", copy.display()),
        None => "no copy could be made".to_owned(),
    };
    match &report.state {
        LoadState::Clean => {}
        LoadState::Unreadable => mark(&format!("{what}: cannot read, defaults in use, {}", kept())),
        LoadState::Pruned(fields) => mark(&format!("{what}: left out: {}, {}", FieldPath::list(fields), kept())),
    }
}

/// Whether timings are recorded (`FILEMAR_TRACE` names a file that could be made).
fn timing() -> bool {
    TRACE.get().is_some_and(|t| t.file.is_some())
}

/// Times a stretch of code: dropped, it records `what` and the milliseconds it took (nothing without
/// `FILEMAR_TRACE`, and then no clock is read).
pub struct Span {
    what: &'static str,
    count: Option<usize>,
    started: Option<Instant>,
}

/// Times the code until the returned [`Span`] is dropped.
pub fn span(what: &'static str) -> Span {
    Span { what, count: None, started: timing().then(Instant::now) }
}

/// Like [`span`], with a count recorded beside it (items, changes).
pub fn span_n(what: &'static str, count: usize) -> Span {
    Span { what, count: Some(count), started: timing().then(Instant::now) }
}

impl Drop for Span {
    fn drop(&mut self) {
        if let Some(started) = self.started {
            record(self.what, self.count, started);
        }
    }
}

fn record(what: &str, count: Option<usize>, started: Instant) {
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    match count {
        Some(n) => mark(&format!("time {what} ({n}): {ms:.3} ms")),
        None => mark(&format!("time {what}: {ms:.3} ms")),
    }
}

/// A timing that begins in one call and ends in another (a navigation until the paint that shows its rows).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stretch {
    /// From going to a folder until its first rows are painted.
    ShowFolder,
    /// From asking for a folder's items again until they are merged.
    Refresh,
    /// From choosing a tab until its list is painted.
    TabSwitch,
}

impl Stretch {
    /// The stretch's name in the trace log.
    fn label(self) -> &'static str {
        match self {
            Stretch::ShowFolder => "show folder",
            Stretch::Refresh => "refresh",
            Stretch::TabSwitch => "tab switch",
        }
    }
}

thread_local! {
    /// The stretches begun and not yet ended: a UI-thread-only cache, as the end has no context to hold the start
    /// in.
    static BEGUN: std::cell::RefCell<Vec<(Stretch, Instant)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Starts `stretch`, ended by [`end`] (a running one starts again).
pub fn begin(stretch: Stretch) {
    if !timing() {
        return;
    }
    BEGUN.with_borrow_mut(|begun| {
        begun.retain(|(s, _)| *s != stretch);
        begun.push((stretch, Instant::now()));
    });
}

/// Ends `stretch` and records it; nothing when it was not begun.
pub fn end(stretch: Stretch) {
    end_n(stretch, None);
}

/// Like [`end`], with a count recorded beside it.
pub fn end_n(stretch: Stretch, count: Option<usize>) {
    if !timing() {
        return;
    }
    let started = BEGUN.with_borrow_mut(|begun| {
        let at = begun.iter().position(|(s, _)| *s == stretch)?;
        Some(begun.swap_remove(at).1)
    });
    if let Some(started) = started {
        record(stretch.label(), count, started);
    }
}

/// Called at the start of every window render: records the first render (later calls do nothing).
pub fn first_frame() {
    // Set by the first render; process-wide because only the process' first frame is traced.
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.swap(true, Ordering::Relaxed) {
        return;
    }
    mark("first render started");
}

/// The steps of one exit; dropping it ends the watch and logs a slow exit.
pub struct ExitWatch {
    started: Instant,
    steps: Arc<Mutex<Vec<(f64, &'static str)>>>,
    done: Arc<AtomicBool>,
}

const WATCHDOG: Duration = Duration::from_secs(4);
/// The process' exit code when the watchdog ended it: the exit hung, which is no normal end for whoever started
/// filemar.
pub const WATCHDOG_EXIT_CODE: i32 = 3;
const SLOW: Duration = Duration::from_secs(1);

fn exit_log() -> PathBuf {
    filemar_core::store::local_data_dir().join("exit.log")
}

fn append_log(started: Instant, steps: &[(f64, &'static str)], note: &str) {
    let mut text = format!("{} exit {note}:", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"));
    for (ms, step) in steps {
        text.push_str(&format!(" {step} {ms:.0} ms;"));
    }
    text.push_str(&format!(" total {:.0} ms\n", started.elapsed().as_secs_f64() * 1000.0));
    let path = exit_log();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(text.as_bytes());
    }
}

impl ExitWatch {
    /// Starts the watchdog: if the exit is not done within 4 s, the process ends anyway, with
    /// [`WATCHDOG_EXIT_CODE`].
    pub fn start() -> Self {
        mark("exit");
        if TRACE.get().is_some_and(|t| t.file.is_some()) {
            mark(&worker_counts());
        }
        let watch = Self { started: Instant::now(), steps: Default::default(), done: Default::default() };
        let (done, steps, started) = (watch.done.clone(), watch.steps.clone(), watch.started);
        let watchdog = std::thread::Builder::new().name("exit-watchdog".into()).spawn(move || {
            std::thread::sleep(WATCHDOG);
            if !done.load(Ordering::Acquire) {
                let steps = steps.lock().map(|s| s.clone()).unwrap_or_default();
                append_log(started, &steps, "stopped by the watchdog after 4 s");
                std::process::exit(WATCHDOG_EXIT_CODE);
            }
        });
        if let Err(e) = watchdog {
            log(&format!("filemar: cannot start the exit-watchdog thread: {e}"));
        }
        watch
    }

    /// Step `what` of the exit is done.
    pub fn step(&self, what: &'static str) {
        mark(what);
        let ms = self.started.elapsed().as_secs_f64() * 1000.0;
        if let Ok(mut steps) = self.steps.lock() {
            steps.push((ms, what));
        }
    }
}

impl Drop for ExitWatch {
    fn drop(&mut self) {
        self.done.store(true, Ordering::Release);
        if self.started.elapsed() > SLOW {
            let steps = self.steps.lock().map(|s| s.clone()).unwrap_or_default();
            append_log(self.started, &steps, "slow");
        }
    }
}

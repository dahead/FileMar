//! Diagnostics: the app's log and the timing of start and exit. [`log`] is the one place the app writes to the
//! console (a debug build's; a release build on Windows has none), and the platform layer's diagnostics come here
//! too ([`PlatformLog`]). `FILEMAR_TRACE=<log>` writes a time stamp (ms since the process started) for each step of
//! startup and exit, and every logged line. Exiting hides the windows at once and runs a watchdog: after 4 s the
//! process ends anyway; exits slower than a second are logged with their steps to `exit.log` in the local data
//! folder.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

struct Trace {
    start: Instant,
    file: Option<Mutex<std::fs::File>>,
}

static TRACE: OnceLock<Trace> = OnceLock::new();

/// Call once, first thing in `main`, with the process start.
pub(crate) fn init(launched: Instant) {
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
pub(crate) fn mark(what: &str) {
    let Some(file) = TRACE.get().and_then(|t| t.file.as_ref()) else { return };
    let line = format!("{:>10.1} ms  {what}\n", since_start());
    if let Ok(mut f) = file.lock() {
        let _ = f.write_all(line.as_bytes());
    }
}

/// Logs `text`: what went wrong where no user can act on it, or what the user was told as well (a notice). To the
/// console and, with `FILEMAR_TRACE`, the trace log.
#[expect(clippy::print_stderr, reason = "the app's one console write")]
pub(crate) fn log(text: &str) {
    eprintln!("{text}");
    mark(text);
}

/// The platform layer's diagnostics go to [`log`] (installed at the start).
pub(crate) struct PlatformLog;

impl filemar_platform::DiagnosticSink for PlatformLog {
    fn write(&self, text: &str) {
        log(text);
    }
}

/// Records what reading the stored file `what` ("settings", "session", "tag index", …) had to leave out and where
/// the file as it was is kept (`<file>.bad`), or that no copy could be made (nothing when it was read cleanly).
pub(crate) fn load_report(what: &str, report: &filemar_core::store::Report) {
    if report.is_clean() {
        return;
    }
    let kept = match &report.copy {
        Some(copy) => format!("kept as {}", copy.display()),
        None => "no copy could be made".to_owned(),
    };
    if report.unreadable {
        mark(&format!("{what}: cannot read, defaults in use, {kept}"));
    } else {
        mark(&format!("{what}: left out: {}, {kept}", report.dropped.join(", ")));
    }
}

/// Called at the start of every window render: records the first render (later calls do nothing).
pub(crate) fn first_frame() {
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.swap(true, Ordering::Relaxed) {
        return;
    }
    mark("first render started");
}

/// The steps of one exit; dropping it ends the watch and logs a slow exit.
pub(crate) struct ExitWatch {
    started: Instant,
    steps: Arc<Mutex<Vec<(f64, &'static str)>>>,
    done: Arc<AtomicBool>,
}

const WATCHDOG: Duration = Duration::from_secs(4);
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
    /// Starts the watchdog: if the exit is not done within 4 s, the process ends anyway.
    pub(crate) fn start() -> Self {
        mark("exit");
        let watch = Self { started: Instant::now(), steps: Default::default(), done: Default::default() };
        let (done, steps, started) = (watch.done.clone(), watch.steps.clone(), watch.started);
        let _ = std::thread::Builder::new().name("exit-watchdog".into()).spawn(move || {
            std::thread::sleep(WATCHDOG);
            if !done.load(Ordering::Acquire) {
                let steps = steps.lock().map(|s| s.clone()).unwrap_or_default();
                append_log(started, &steps, "stopped by the watchdog after 4 s");
                std::process::exit(0);
            }
        });
        watch
    }

    /// Step `what` of the exit is done.
    pub(crate) fn step(&self, what: &'static str) {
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

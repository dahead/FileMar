//! The self-test's log file: appending to it, and the exit a self-test expects (logged by `main` once GPUI's run
//! loop has ended, or as failed by a watchdog).

use std::path::PathBuf;
use std::time::Instant;

/// The exit a self-test started: log file, what is checked, and when.
static EXIT: std::sync::Mutex<Option<(PathBuf, String, Instant)>> = std::sync::Mutex::new(None);
/// filemar must have exited this long after a self-test asked it to.
const EXIT_LIMIT: std::time::Duration = std::time::Duration::from_secs(8);

/// A self-test makes filemar exit now ("windows", "exit"): [`exited`] logs `label` as passed once GPUI's run loop
/// has ended; a watchdog logs it as failed and ends the process if that does not happen in time.
pub(crate) fn expect_exit(log: &std::path::Path, label: String) {
    *EXIT.lock().unwrap_or_else(|e| e.into_inner()) = Some((log.to_path_buf(), label, Instant::now()));
    let _ = std::thread::Builder::new().name("bench-exit".into()).spawn(|| {
        std::thread::sleep(EXIT_LIMIT);
        if let Some((log, label, _)) = EXIT.lock().unwrap_or_else(|e| e.into_inner()).take() {
            append_log(&log, &format!("FAILED {label}: still running after {} s\n\n", EXIT_LIMIT.as_secs()));
            std::process::exit(1);
        }
    });
}

/// GPUI's run loop ended (every window closed, the quit handlers ran): logs an expected exit as passed.
pub(crate) fn exited() {
    if let Some((log, label, t0)) = EXIT.lock().unwrap_or_else(|e| e.into_inner()).take() {
        append_log(&log, &format!("OK     {label}   {:.0} ms\n\n", t0.elapsed().as_secs_f64() * 1000.0));
    }
}

/// Appends `text` to the log file and prints it to stderr.
pub(crate) fn append_log(log: &std::path::Path, text: &str) {
    use std::io::Write;
    let written =
        std::fs::OpenOptions::new().create(true).append(true).open(log).and_then(|mut f| f.write_all(text.as_bytes()));
    if let Err(e) = written {
        eprintln!("cannot write {}: {e}", log.display());
    }
    eprint!("{text}");
}

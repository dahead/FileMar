//! One rsync run: the process with its output read on a thread, progress from `--info=progress2` into the job's
//! [`Progress`], Cancel ends the process, rsync's (or ssh's) error text goes into the card. The dry run of the
//! sync pair dialog's preview runs the same way without progress and counts what would happen.

use filemar_core::cloud::{self, DryRun, RsyncPathFlavor, RunMode, SyncPair, SyncRun};
use filemar_core::job::JobResult;
use filemar_fs::control::Control;
use filemar_fs::time::Timestamp;
use filemar_fs::transfer::{OpCause, OpError, OpOutcome, Phase, Progress};
use filemar_i18n::t;
use std::io::Read as _;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// How often a run looks whether it was cancelled.
const CANCEL_POLL: Duration = Duration::from_millis(100);

/// The rsync process of `pair` in `mode`, with the program's folder first in the `PATH` so a
/// Windows build finds its own ssh.
fn command(program: &Path, pair: &SyncPair, mode: RunMode, flavor: RsyncPathFlavor) -> Command {
    let platform = filemar_platform::current();
    let mut command = Command::new(program);
    platform.launcher().hide_console(&mut command);
    if let Some(dir) = program.parent() {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let paths = std::iter::once(dir.to_path_buf()).chain(std::env::split_paths(&path));
        if let Ok(joined) = std::env::join_paths(paths) {
            command.env("PATH", joined);
        }
    }
    command
        .args(pair.arguments(mode, flavor).unwrap_or_default())
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

/// Reads `child`'s output on threads: stdout in pieces split at `\r` and `\n` (progress lines) to `lines`, all of
/// stderr at the end. A reader that cannot start fails the run (the process would block on a full pipe).
fn read_output(child: &mut Child, lines: mpsc::Sender<String>) -> std::io::Result<std::thread::JoinHandle<String>> {
    if let Some(mut out) = child.stdout.take() {
        filemar_ui_base::worker::start("rsync-output", move || {
            let (mut buf, mut line) = ([0u8; 4096], Vec::new());
            while let Ok(n) = out.read(&mut buf) {
                if n == 0 {
                    break;
                }
                for &b in &buf[..n] {
                    if b == b'\r' || b == b'\n' {
                        if !line.is_empty() && lines.send(String::from_utf8_lossy(&line).into_owned()).is_err() {
                            return;
                        }
                        line.clear();
                    } else {
                        line.push(b);
                    }
                }
            }
        })?;
    }
    let mut err = child.stderr.take();
    filemar_ui_base::worker::start("rsync-errors", move || {
        let mut text = String::new();
        if let Some(err) = err.as_mut() {
            let _ = err.read_to_string(&mut text);
        }
        text
    })
}

/// What the run said when it failed: ssh's refused login as "needs an SSH key", else rsync's last error lines.
fn failure(pair: &SyncPair, code: Option<i32>, stderr: &str) -> String {
    let refused = ["Permission denied", "Host key verification failed", "Too many authentication failures"];
    if let Some(host) = pair.remote.as_ref().and_then(|r| r.host())
        && refused.iter().any(|r| stderr.contains(r))
    {
        return filemar_i18n::tf!("cloud.needs_ssh_key", host);
    }
    // rsync's own follow-up lines ("connection unexpectedly closed", "rsync error: … (code 255)") only repeat that
    // something failed; the lines before them say what.
    let all: Vec<&str> = stderr.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let noise = |l: &&str| l.starts_with("rsync error:") || l.starts_with("rsync: connection unexpectedly closed");
    let telling: Vec<&str> = all.iter().copied().filter(|l| !noise(l)).collect();
    let lines = if telling.is_empty() { all } else { telling };
    match lines.as_slice() {
        [] => filemar_i18n::tf!("cloud.rsync_exit_code", code.unwrap_or(-1)),
        all => all[all.len().saturating_sub(3)..].join("\n"),
    }
}

/// Runs `pair` as an operations-panel job: the job's result and the run to record as the pair's last one.
pub(crate) fn run(
    program: &Path,
    pair: &SyncPair,
    flavor: RsyncPathFlavor,
    control: &Control,
    progress: &Progress,
) -> (JobResult, SyncRun) {
    // The error belongs to the pair; of its sides only the local folder is a path (the other one may be a server).
    let anchor = pair.local.as_ref().map(|p| p.to_path_buf()).unwrap_or_default();
    let mut outcome = OpOutcome::default();
    let result = run_process(program, pair, flavor, control, progress);
    let message = match &result {
        Ok(()) => String::new(),
        Err(e) => e.clone(),
    };
    if !message.is_empty() && !control.is_cancelled() {
        outcome.errors.push(OpError::new(anchor, OpCause::Reported(message.clone())));
    }
    let ok = result.is_ok();
    let at = Some(Timestamp::now());
    let message = if control.is_cancelled() { t("cloud.sync_cancelled").to_owned() } else { message };
    (JobResult { outcome, undo: None }, SyncRun { at, ok, message })
}

fn run_process(
    program: &Path,
    pair: &SyncPair,
    flavor: RsyncPathFlavor,
    control: &Control,
    progress: &Progress,
) -> Result<(), String> {
    let mut child =
        command(program, pair, RunMode::Run, flavor).spawn().map_err(|e| format!("{}: {e}", program.display()))?;
    progress.set_phase(Phase::Running);
    progress.set_counting(true);
    if let Some(local) = &pair.local {
        progress.set_current(local);
    }
    let (tx, rx) = mpsc::channel();
    let stderr = match read_output(&mut child, tx) {
        Ok(stderr) => stderr,
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e.to_string());
        }
    };
    let mut sent = 0u64;
    loop {
        match rx.recv_timeout(CANCEL_POLL) {
            Ok(line) => {
                if let Some(p) = cloud::parse_rsync_progress(&line) {
                    // progress2 gives the bytes so far and the share of the whole: the total follows from both.
                    if p.percent > 0 {
                        progress.set_counting(false);
                        progress.set_totals(p.bytes.saturating_mul(100) / u64::from(p.percent), 0);
                    }
                    progress.add_bytes(p.bytes.saturating_sub(sent));
                    sent = sent.max(p.bytes);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if control.is_cancelled() {
            let _ = child.kill();
            break;
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    // After a cancel the ssh that rsync started may still hold the error pipe (a stalled server): its reader is
    // left to end with it instead of holding the job.
    if control.is_cancelled() {
        return Ok(());
    }
    let errors = stderr.join().unwrap_or_default();
    if status.success() {
        return Ok(());
    }
    Err(failure(pair, status.code(), &errors))
}

/// The preview: a dry run of `pair` (blocking, on a worker).
pub(crate) fn dry_run(program: &Path, pair: &SyncPair, flavor: RsyncPathFlavor) -> Result<DryRun, String> {
    let mut command = command(program, pair, RunMode::Preview, flavor);
    let out = command.output().map_err(|e| format!("{}: {e}", program.display()))?;
    if !out.status.success() {
        return Err(failure(pair, out.status.code(), &String::from_utf8_lossy(&out.stderr)));
    }
    Ok(cloud::parse_rsync_dry_run(&String::from_utf8_lossy(&out.stdout)))
}

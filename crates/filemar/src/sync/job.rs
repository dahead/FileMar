//! One rsync run: the process with its output read on a thread, progress from `--info=progress2` into the job's
//! [`Progress`], Cancel ends the process, rsync's (or ssh's) error text goes into the card. The dry run of the
//! sync pair dialog's preview runs the same way without progress and counts what would happen.

use filemar_core::cloud::rsync::{self, DryRun, PathStyle, SyncPair};
use filemar_core::cloud::{SyncRun, rsync::Direction};
use filemar_core::control::Control;
use filemar_core::file_ops::{JobResult, OpError, OpOutcome, Phase, Progress};
use filemar_core::i18n::t;
use filemar_platform::Platform;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// How often a run looks whether it was cancelled.
const CANCEL_POLL: Duration = Duration::from_millis(100);

/// The rsync process of `pair` (`dry_run`: the preview), with the program's folder first in the `PATH` so a
/// Windows build finds its own ssh.
fn command(platform: &dyn Platform, program: &Path, pair: &SyncPair, dry_run: bool, style: PathStyle) -> Command {
    let mut command = Command::new(program);
    platform.hide_console(&mut command);
    if let Some(dir) = program.parent() {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let paths = std::iter::once(dir.to_path_buf()).chain(std::env::split_paths(&path));
        if let Ok(joined) = std::env::join_paths(paths) {
            command.env("PATH", joined);
        }
    }
    command
        .args(pair.arguments(dry_run, style))
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

/// Reads `child`'s output on threads: stdout in pieces split at `\r` and `\n` (progress lines) to `lines`, all of
/// stderr at the end.
fn read_output(child: &mut Child, lines: mpsc::Sender<String>) -> std::thread::JoinHandle<String> {
    if let Some(mut out) = child.stdout.take() {
        std::thread::spawn(move || {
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
        });
    }
    let mut err = child.stderr.take();
    std::thread::spawn(move || {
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
    if rsync::is_remote(&pair.remote) && refused.iter().any(|r| stderr.contains(r)) {
        let host = pair.remote.split(':').next().unwrap_or_default();
        return filemar_core::tf!("cloud.needs_ssh_key", host);
    }
    // rsync's own follow-up lines ("connection unexpectedly closed", "rsync error: … (code 255)") only repeat that
    // something failed; the lines before them say what.
    let all: Vec<&str> = stderr.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let noise = |l: &&str| l.starts_with("rsync error:") || l.starts_with("rsync: connection unexpectedly closed");
    let telling: Vec<&str> = all.iter().copied().filter(|l| !noise(l)).collect();
    let lines = if telling.is_empty() { all } else { telling };
    match lines.as_slice() {
        [] => filemar_core::tf!("cloud.rsync_exit_code", code.unwrap_or(-1)),
        all => all[all.len().saturating_sub(3)..].join("\n"),
    }
}

/// Runs `pair` as an operations-panel job; records the run as the pair's last one.
pub fn run(
    platform: &'static dyn Platform,
    program: &Path,
    pair: &SyncPair,
    style: PathStyle,
    control: &Control,
    progress: &Progress,
) -> JobResult {
    let target = PathBuf::from(if pair.direction == Direction::Upload { &pair.remote } else { &pair.local });
    let mut outcome = OpOutcome::default();
    let result = run_process(platform, program, pair, style, control, progress);
    let message = match &result {
        Ok(()) => String::new(),
        Err(e) => e.clone(),
    };
    if !message.is_empty() && !control.is_cancelled() {
        outcome.errors.push(OpError { path: target, message: message.clone() });
    }
    let ok = result.is_ok();
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let message = if control.is_cancelled() { t("cloud.sync_cancelled").to_owned() } else { message };
    super::finished(&pair.id, SyncRun { at, ok, message });
    JobResult { outcome, undo: None }
}

fn run_process(
    platform: &'static dyn Platform,
    program: &Path,
    pair: &SyncPair,
    style: PathStyle,
    control: &Control,
    progress: &Progress,
) -> Result<(), String> {
    let mut child =
        command(platform, program, pair, false, style).spawn().map_err(|e| format!("{}: {e}", program.display()))?;
    progress.set_phase(Phase::Running);
    progress.set_counting(true);
    progress.set_current(Path::new(&pair.local));
    let (tx, rx) = mpsc::channel();
    let stderr = read_output(&mut child, tx);
    let mut sent = 0u64;
    loop {
        match rx.recv_timeout(CANCEL_POLL) {
            Ok(line) => {
                if let Some(p) = rsync::parse_progress(&line) {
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
pub fn dry_run(platform: &dyn Platform, program: &Path, pair: &SyncPair, style: PathStyle) -> Result<DryRun, String> {
    let mut command = command(platform, program, pair, true, style);
    let out = command.output().map_err(|e| format!("{}: {e}", program.display()))?;
    if !out.status.success() {
        return Err(failure(pair, out.status.code(), &String::from_utf8_lossy(&out.stderr)));
    }
    Ok(rsync::parse_dry_run(&String::from_utf8_lossy(&out.stdout)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failures_say_what_to_do() {
        let pair = SyncPair { remote: "alice@web:/srv".into(), local: "/a".into(), ..Default::default() };
        let refused = "alice@web: Permission denied (publickey,password).\nrsync: connection unexpectedly closed";
        assert!(failure(&pair, Some(255), refused).contains("web"));
        let local = SyncPair { remote: "/mnt/x".into(), ..pair };
        let text =
            "rsync: [Receiver] mkdir \"/mnt/x\" failed: No such file or directory (2)\nrsync error: error in file IO";
        assert!(failure(&local, Some(11), text).contains("mkdir"));
        assert!(!failure(&local, Some(11), "").is_empty());
        let dns = "ssh: Could not resolve hostname web: Name or service not known\n\
                   rsync: connection unexpectedly closed (0 bytes received so far) [sender]\n\
                   rsync error: unexplained error (code 255) at io.c(232) [sender=3.2.7]";
        assert_eq!(failure(&local, Some(255), dns), "ssh: Could not resolve hostname web: Name or service not known");
    }
}

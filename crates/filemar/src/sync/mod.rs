//! rsync sync pairs at run time: which rsync program is used (found once in the background, again when the setting
//! changes), which pairs are running, and their runs as operations-panel jobs (`job.rs`). A finished run is handed
//! to a foreground task that keeps it as the pair's last run in the session. filemar asks for no password: ssh runs
//! with `BatchMode=yes`, so a server without the user's SSH key fails with a message saying so.

pub(crate) mod job;

use crate::shared::Shared;
use filemar_core::cloud::SyncRun;
use filemar_core::cloud::{PathStyle, SyncPair};
use futures::StreamExt as _;
use gpui::{App, BorrowAppContext as _};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

/// The rsync program as last looked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Rsync {
    /// The setting it was found for ("": looked up).
    pub(crate) setting: String,
    pub(crate) program: Option<PathBuf>,
    /// The first line of `rsync --version`.
    pub(crate) version: Option<String>,
    pub(crate) style: PathStyle,
}

#[derive(Default)]
struct State {
    rsync: Option<Rsync>,
    /// A look for the program is under way for this setting.
    looking: Option<String>,
    running: Vec<String>,
}

/// A static, not a GPUI global: the thread that looks for the rsync program records it.
static STATE: Mutex<State> = Mutex::new(State { rsync: None, looking: None, running: Vec::new() });
/// Bumped when the program was found or a pair started or ended (the navigation pane rebuilds its rows).
static VERSION: AtomicU64 = AtomicU64::new(0);
/// Finished runs for the foreground task (pair id, run).
static DONE: OnceLock<futures::channel::mpsc::UnboundedSender<(String, SyncRun)>> = OnceLock::new();

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(crate) fn version() -> u64 {
    VERSION.load(Ordering::Relaxed)
}

fn changed(repaint: Option<&crate::worker::Repaint>) {
    VERSION.fetch_add(1, Ordering::Relaxed);
    if let Some(repaint) = repaint {
        repaint();
    }
}

/// Starts the task that keeps finished runs in the session and looks for rsync (once per process).
pub(crate) fn init(cx: &mut App) {
    if DONE.get().is_some() {
        return;
    }
    let shared = Shared::get(cx);
    let _ = rsync(&shared.settings.cloud.rsync.program, &shared.network.repaint());
    let (tx, mut rx) = futures::channel::mpsc::unbounded::<(String, SyncRun)>();
    let _ = DONE.set(tx);
    cx.spawn(async move |cx| {
        while let Some((id, run)) = rx.next().await {
            cx.update(|cx| {
                cx.update_global::<Shared, _>(|s, _| {
                    s.session.sync_runs.insert(id, run);
                    s.session_dirty = true;
                });
                changed(None);
                cx.refresh_windows();
            });
        }
    })
    .detach();
}

/// The rsync program for the `setting`; `None` while it is being looked for (a worker looks, then repaints).
pub(crate) fn rsync(setting: &str, repaint: &crate::worker::Repaint) -> Option<Rsync> {
    let mut s = state();
    if let Some(found) = s.rsync.as_ref().filter(|r| r.setting == setting) {
        return Some(found.clone());
    }
    if s.looking.as_deref() != Some(setting) {
        s.looking = Some(setting.to_owned());
        let (setting, repaint) = (setting.to_owned(), repaint.clone());
        let _ = std::thread::Builder::new().name("rsync-find".into()).spawn(move || {
            let found = find(&setting);
            let mut s = state();
            if s.looking.as_deref() == Some(setting.as_str()) {
                s.looking = None;
                s.rsync = Some(found);
            }
            drop(s);
            changed(Some(&repaint));
        });
    }
    None
}

/// Looks for rsync (blocking) and asks it for its version.
fn find(setting: &str) -> Rsync {
    let platform = filemar_platform::current();
    let program = match setting.trim() {
        "" => platform.launcher().find_program("rsync"),
        path => Some(PathBuf::from(path)).filter(|p| p.is_file()),
    };
    let version = program.as_ref().and_then(|p| {
        let mut command = std::process::Command::new(p);
        platform.launcher().hide_console(&mut command);
        let out = command.arg("--version").stdin(std::process::Stdio::null()).output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        text.lines().next().map(|l| l.trim().to_owned())
    });
    // A program that does not answer `--version` like rsync is no rsync.
    let program = program.filter(|_| version.as_deref().is_some_and(|v| v.contains("rsync")));
    let style = program.as_deref().map_or(PathStyle::Native, |p| platform.launcher().rsync_path_style(p));
    Rsync { setting: setting.to_owned(), program, version, style }
}

pub(crate) fn is_running(pair: &str) -> bool {
    state().running.iter().any(|p| p == pair)
}

/// Starts a run of `pair` in the operations panel (nothing when it already runs or rsync is missing).
pub(crate) fn start(pair: &SyncPair, origin: &str, cx: &mut App) -> Result<(), String> {
    init(cx);
    let shared = Shared::get(cx);
    if let Some(problem) = pair.problem() {
        return Err(filemar_i18n::t(problem).to_owned());
    }
    let repaint = shared.network.repaint();
    let Some(rsync) = rsync(&shared.settings.cloud.rsync.program, &repaint) else {
        return Err(filemar_i18n::t("cloud.rsync_looking").to_owned());
    };
    let Some(program) = rsync.program else { return Err(filemar_i18n::t("cloud.rsync_missing").to_owned()) };
    {
        let mut s = state();
        if s.running.contains(&pair.id) {
            return Ok(());
        }
        s.running.push(pair.id.clone());
    }
    changed(None);
    let (run_pair, style) = (pair.clone(), rsync.style);
    let run = crate::ops::JobBody::new(move |c, p| {
        let (result, run) = job::run(&program, &run_pair, style, c, p);
        finished(&run_pair.id, run);
        result
    });
    let spec = crate::ops::JobSpec::Rsync { pair: pair.clone(), run };
    crate::ops::start_job(spec, filemar_fs::transfer::ConflictPolicy::Ask, origin, cx);
    cx.refresh_windows();
    Ok(())
}

/// A run ended (called by the job on its thread).
fn finished(pair: &str, run: SyncRun) {
    state().running.retain(|p| p != pair);
    changed(None);
    if let Some(tx) = DONE.get() {
        let _ = tx.unbounded_send((pair.to_owned(), run));
    }
}

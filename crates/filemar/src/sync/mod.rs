//! rsync sync pairs at run time: which rsync program is used (found once in the background, again when the setting
//! changes), which pairs are running, and their runs as operations-panel jobs. A finished run is handed
//! to a foreground task that keeps it as the pair's last run in the session. filemar asks for no password: ssh runs
//! with `BatchMode=yes`, so a server without the user's SSH key fails with a message saying so.

pub(crate) mod job;

use crate::app_state::session_store::SessionStore;
use crate::app_state::settings_store::SettingsStore;
use crate::network::NetworkMonitor;
use filemar_core::cloud::SyncRun;
use filemar_core::cloud::{PairProblem, RsyncPathFlavor, RsyncProgram, SyncPair, SyncPairId};
use filemar_core::session::WindowId;
use futures::StreamExt as _;
use futures::channel::mpsc::UnboundedSender;
use gpui::App;
use gpui::Global;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The rsync program as last looked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Rsync {
    /// The setting it was found for.
    pub(crate) setting: RsyncProgram,
    pub(crate) program: Option<PathBuf>,
    /// The first line of `rsync --version`.
    pub(crate) version: Option<String>,
    pub(crate) flavor: RsyncPathFlavor,
}

#[derive(Default)]
struct State {
    rsync: Option<Rsync>,
    /// A look for the program is under way for this setting.
    looking: Option<RsyncProgram>,
    running: Vec<SyncPairId>,
}

/// What the UI thread and the threads that look for rsync or run a pair share.
#[derive(Default)]
struct SyncState {
    state: Mutex<State>,
    /// Bumped when the program was found or a pair started or ended (the navigation pane rebuilds its rows).
    version: AtomicU64,
}

impl SyncState {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn changed(&self, repaint: Option<&filemar_ui_base::worker::Repaint>) {
        self.version.fetch_add(1, Ordering::Relaxed);
        if let Some(repaint) = repaint {
            repaint();
        }
    }

    /// A run ended (called by the job on its thread): the pair no longer runs, its run goes to `done`.
    fn finished(&self, pair: SyncPairId, run: SyncRun, done: &UnboundedSender<(SyncPairId, SyncRun)>) {
        self.lock().running.retain(|p| *p != pair);
        self.changed(None);
        let _ = done.unbounded_send((pair, run));
    }
}

/// The process's rsync state and the sender of finished runs (to the task that keeps them in the session).
struct Syncs {
    shared: Arc<SyncState>,
    done: UnboundedSender<(SyncPairId, SyncRun)>,
}

impl Global for Syncs {}

/// The global, made the first time with the task that keeps finished runs in the session.
fn syncs(cx: &mut App) -> &Syncs {
    if !cx.has_global::<Syncs>() {
        let (done, mut rx) = futures::channel::mpsc::unbounded::<(SyncPairId, SyncRun)>();
        let shared = Arc::new(SyncState::default());
        let state = shared.clone();
        cx.spawn(async move |cx| {
            while let Some((id, run)) = rx.next().await {
                cx.update(|cx| {
                    SessionStore::change(cx, |s| s.sync_runs.insert(id, run));
                    state.changed(None);
                    cx.refresh_windows();
                });
            }
        })
        .detach();
        cx.set_global(Syncs { shared, done });
    }
    cx.global::<Syncs>()
}

/// The rsync pairs' state for the navigation pane's rows: bumped on every change (0 before anything happened).
pub(crate) fn version(cx: &App) -> u64 {
    cx.try_global::<Syncs>().map_or(0, |s| s.shared.version.load(Ordering::Relaxed))
}

/// Makes the global and looks for rsync (once per process).
pub(crate) fn init(cx: &mut App) {
    if cx.has_global::<Syncs>() {
        return;
    }
    syncs(cx);
    let settings = SettingsStore::read(cx);
    let _ = rsync(&settings.tools.cloud.rsync.program, &NetworkMonitor::get(cx).repaint(), cx);
}

/// The rsync program for the `setting`; `None` while it is being looked for (a worker looks, then repaints) and
/// before [`init`] (the first window does it when it opens).
pub(crate) fn rsync(setting: &RsyncProgram, repaint: &filemar_ui_base::worker::Repaint, cx: &App) -> Option<Rsync> {
    let shared = cx.try_global::<Syncs>()?.shared.clone();
    let mut s = shared.lock();
    if let Some(found) = s.rsync.as_ref().filter(|r| r.setting == *setting) {
        return Some(found.clone());
    }
    if s.looking.as_ref() != Some(setting) {
        s.looking = Some(setting.clone());
        let (setting, repaint, state) = (setting.clone(), repaint.clone(), shared.clone());
        filemar_ui_base::worker::detach("rsync-find", move || {
            let found = find(&setting);
            let mut s = state.lock();
            if s.looking.as_ref() == Some(&setting) {
                s.looking = None;
                s.rsync = Some(found);
            }
            drop(s);
            state.changed(Some(&repaint));
        });
    }
    None
}

/// Looks for rsync (blocking) and asks it for its version.
fn find(setting: &RsyncProgram) -> Rsync {
    let platform = filemar_platform::current();
    let program = match setting {
        RsyncProgram::Lookup => platform.launcher().find_program("rsync"),
        RsyncProgram::Path(path) => Some(path.to_path_buf()).filter(|p| p.is_file()),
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
    let flavor = program.as_deref().map_or(RsyncPathFlavor::Native, |p| platform.launcher().rsync_path_flavor(p));
    Rsync { setting: setting.clone(), program, version, flavor }
}

/// The pairs running now (none before anything happened).
pub(crate) fn running(cx: &App) -> Vec<SyncPairId> {
    cx.try_global::<Syncs>().map(|s| s.shared.lock().running.clone()).unwrap_or_default()
}

pub(crate) fn is_running(pair: SyncPairId, cx: &App) -> bool {
    cx.try_global::<Syncs>().is_some_and(|s| s.shared.lock().running.contains(&pair))
}

/// Why a pair did not start.
#[derive(Debug)]
pub(crate) enum StartRefusal {
    /// The pair is incomplete.
    Pair(PairProblem),
    /// The rsync program is still being looked for.
    Looking,
    /// No rsync program was found.
    Missing,
}

impl std::fmt::Display for StartRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StartRefusal::Pair(problem) => problem.fmt(f),
            StartRefusal::Looking => f.write_str(filemar_i18n::t("cloud.rsync_looking")),
            StartRefusal::Missing => f.write_str(filemar_i18n::t("cloud.rsync_missing")),
        }
    }
}

impl std::error::Error for StartRefusal {}

/// Starts a run of `pair` in the operations panel (nothing when it already runs).
pub(crate) fn start(pair: &SyncPair, origin: &WindowId, cx: &mut App) -> Result<(), StartRefusal> {
    init(cx);
    if let Some(problem) = pair.problem() {
        return Err(StartRefusal::Pair(problem));
    }
    let repaint = NetworkMonitor::get(cx).repaint();
    let Some(rsync) = rsync(&SettingsStore::read(cx).tools.cloud.rsync.program, &repaint, cx) else {
        return Err(StartRefusal::Looking);
    };
    let Some(program) = rsync.program else { return Err(StartRefusal::Missing) };
    let syncs = syncs(cx);
    let (state, done) = (syncs.shared.clone(), syncs.done.clone());
    {
        let mut s = state.lock();
        if s.running.contains(&pair.id) {
            return Ok(());
        }
        s.running.push(pair.id);
    }
    state.changed(None);
    let (run_pair, flavor) = (pair.clone(), rsync.flavor);
    let run = crate::ops::JobBody::new(move |c, p| {
        let (result, run) = job::run(&program, &run_pair, flavor, c, p);
        state.finished(run_pair.id, run, &done);
        result
    });
    let spec = crate::ops::JobSpec::Rsync { pair: pair.clone(), run };
    crate::ops::start_job(spec, filemar_fs::transfer::ConflictPolicy::Ask, origin, cx);
    cx.refresh_windows();
    Ok(())
}

//! Self-update for all windows: a background thread checks the sources 20 s after the start and every 4 hours
//! (or when asked), "Update now" downloads and checks the package on a worker, and the runner swaps the program
//! and restarts with the session ([`crate::app::Request::InstallUpdate`]). Every window shows the state in its
//! status bar and on the settings' updates page; workers wake all windows through the runner.
#![allow(clippy::partial_pub_fields, reason = "migrated in M6")]

mod check;
mod download;
pub(crate) mod fetch;

use filemar_core::settings::Settings;
use filemar_core::update::{self, PackageKind, Release};
use filemar_fs::control::Control;
use filemar_platform::Installation;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// Repaints every window (set by the runner).
pub(crate) type Waker = Box<dyn Fn() + Send + Sync>;

#[derive(Clone, Debug, Default)]
pub(crate) enum Phase {
    /// Not checked yet.
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Downloading {
        release: Release,
        done: u64,
        total: u64,
    },
    /// Downloaded and checked: the new program waits at `new_exe` for the restart.
    Ready {
        release: Release,
        new_exe: PathBuf,
    },
    /// The last check or download failed; `release` is the update that was being downloaded, if any.
    Failed {
        message: String,
        release: Option<Release>,
    },
}

#[derive(Default)]
pub(crate) struct State {
    pub(crate) phase: Phase,
    /// Local time of the last finished check ("14:32").
    pub(crate) checked_at: Option<String>,
    /// Id and control of the running download.
    download: Option<(u64, Control)>,
    next_download: u64,
}

#[derive(Default)]
struct Config {
    enabled: bool,
    sources: String,
    skipped: String,
    /// "Check now" was asked for.
    manual: bool,
}

struct Inner {
    /// How filemar is installed (`None`: a package manager owns it), looked up once.
    installation: Option<Installation>,
    state: Mutex<State>,
    config: Mutex<Config>,
    trigger: Condvar,
    waker: OnceLock<Waker>,
    /// Held by a download worker for its whole run: this process's `.download-<pid>` and `.new-<pid>` files belong to
    /// one worker at a time (a cancelled one still running would otherwise break or remove the next one's files).
    files: Mutex<()>,
}

impl Inner {
    fn wake(&self) {
        if let Some(wake) = self.waker.get() {
            wake();
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn set_phase(&self, phase: Phase) {
        self.lock().phase = phase;
        self.wake();
    }

    /// The package kind to look for: the installed one, or the usual one of this OS for packaged installs (they are
    /// only told about new versions).
    fn package_kind(&self) -> PackageKind {
        match &self.installation {
            Some(inst) => inst.kind,
            None if std::env::consts::OS == "windows" => PackageKind::Zip,
            None => PackageKind::Tarball,
        }
    }
}

pub(crate) struct Updater {
    inner: Arc<Inner>,
}

impl Updater {
    pub(crate) fn new(settings: &Settings) -> Self {
        let platform = filemar_platform::current();
        let inner = Arc::new(Inner {
            installation: platform.system().installation(),
            state: Mutex::new(State::default()),
            config: Mutex::new(Config::default()),
            trigger: Condvar::new(),
            waker: OnceLock::new(),
            files: Mutex::new(()),
        });
        let updater = Self { inner };
        updater.configure(settings);
        updater
    }

    /// Starts the checking thread and removes leftovers of an earlier update (once, by the runner); `leftovers`
    /// `None` while other filemar processes run and this one replaced none of them (their files are theirs).
    pub(crate) fn start(&self, waker: Waker, leftovers: Option<update::Leftovers>) {
        if self.inner.waker.set(waker).is_err() {
            return;
        }
        if let (Some(inst), Some(leftovers)) = (self.inner.installation.clone(), leftovers) {
            let _ = std::thread::Builder::new().name("update-cleanup".into()).spawn(move || {
                // Right after an update the old program may still be locked for a moment (Windows).
                for _ in 0..20 {
                    if update::cleanup(&inst.exe, leftovers) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(250));
                }
            });
        }
        let inner = self.inner.clone();
        let _ = std::thread::Builder::new().name("update-check".into()).spawn(move || check_loop(&inner));
    }

    /// Follows changed settings (automatic checks, sources, skipped version).
    pub(crate) fn configure(&self, settings: &Settings) {
        let mut config = self.inner.config.lock().unwrap_or_else(|e| e.into_inner());
        config.enabled = settings.check_for_updates;
        config.sources.clone_from(&settings.update_url);
        config.skipped.clone_from(&settings.skipped_update);
        self.inner.trigger.notify_all();
    }

    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        self.inner.lock()
    }

    /// The program file an update replaces; `None` when a package manager updates filemar.
    pub(crate) fn installation(&self) -> Option<&Installation> {
        self.inner.installation.as_ref()
    }

    /// Checks all sources now (also when automatic checks are off, and including a skipped version).
    pub(crate) fn check_now(&self) {
        let busy = matches!(self.state().phase, Phase::Checking | Phase::Downloading { .. } | Phase::Ready { .. });
        if busy {
            return;
        }
        self.inner.config.lock().unwrap_or_else(|e| e.into_inner()).manual = true;
        self.inner.trigger.notify_all();
    }

    /// Downloads the available update (or retries a failed download).
    pub(crate) fn download(&self) {
        let Some(inst) = self.inner.installation.clone() else { return };
        let mut state = self.state();
        let release = match &state.phase {
            Phase::Available(release) | Phase::Failed { release: Some(release), .. } => release.clone(),
            _ => return,
        };
        let control = Control::new();
        let id = state.next_download;
        state.next_download += 1;
        state.download = Some((id, control.clone()));
        let total = release.package.size;
        state.phase = Phase::Downloading { release: release.clone(), done: 0, total };
        drop(state);
        let inner = self.inner.clone();
        let _ = std::thread::Builder::new()
            .name("update-download".into())
            .spawn(move || download::run(&inner, id, release, inst, control));
        self.inner.wake();
    }

    /// Stops the download; the update stays available.
    pub(crate) fn cancel(&self) {
        let mut state = self.state();
        if let Some((_, control)) = state.download.take() {
            control.cancel();
        }
        if let Phase::Downloading { release, .. } = &state.phase {
            state.phase = Phase::Available(release.clone());
        }
    }

    /// Hides the available version from automatic checks (the caller saves the settings).
    pub(crate) fn skip(&self, settings: &mut Settings) {
        let mut state = self.state();
        if let Phase::Available(release) = &state.phase {
            settings.skipped_update = release.version.to_string();
            state.phase = Phase::UpToDate;
        }
    }

    /// Program file and the downloaded new one, when an update is ready to be installed.
    pub(crate) fn ready(&self) -> Option<(PathBuf, PathBuf)> {
        let exe = self.inner.installation.as_ref()?.exe.clone();
        match &self.state().phase {
            Phase::Ready { new_exe, .. } => Some((exe, new_exe.clone())),
            _ => None,
        }
    }

    /// Installing failed; the update can be downloaded again.
    pub(crate) fn install_failed(&self, message: String) {
        let mut state = self.state();
        let release = match &state.phase {
            Phase::Ready { release, .. } => Some(release.clone()),
            _ => None,
        };
        state.phase = Phase::Failed { message, release };
    }
}

fn check_loop(inner: &Inner) {
    let mut due = Instant::now() + Duration::from_secs(update::FIRST_CHECK_DELAY_SECS);
    let interval = Duration::from_secs(update::CHECK_INTERVAL_SECS);
    loop {
        let (manual, sources, skipped) = {
            let mut config = inner.config.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                let now = Instant::now();
                if config.manual || (config.enabled && now >= due) {
                    break;
                }
                let wait = if config.enabled { due - now } else { interval };
                config = inner.trigger.wait_timeout(config, wait).unwrap_or_else(|e| e.into_inner()).0;
            }
            let manual = std::mem::take(&mut config.manual);
            (manual, config.sources.clone(), config.skipped.clone())
        };
        due = Instant::now() + interval;
        // An automatic check leaves a found, running or finished update alone.
        let busy = matches!(
            inner.lock().phase,
            Phase::Available(_) | Phase::Downloading { .. } | Phase::Ready { .. } | Phase::Checking
        );
        if busy && !manual {
            continue;
        }
        inner.set_phase(Phase::Checking);
        let result = check::run(&sources, inner.package_kind());
        let phase = match result {
            Ok(Some(release)) if manual || release.version.to_string() != skipped => Phase::Available(release),
            Ok(_) => Phase::UpToDate,
            Err(e) => Phase::Failed { message: e.to_string(), release: None },
        };
        let mut state = inner.lock();
        state.checked_at = Some(chrono::Local::now().format("%H:%M").to_string());
        state.phase = phase;
        drop(state);
        inner.wake();
    }
}

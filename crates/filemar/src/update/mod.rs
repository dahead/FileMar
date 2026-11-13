//! Self-update for all windows: a background thread checks the sources 20 s after the start and every 4 hours
//! (or when asked), "Update now" downloads and checks the package on a worker, and the runner swaps the program
//! and restarts with the session ([`crate::app::Request::InstallUpdate`]). Every window shows the state in its
//! status bar and on the settings' updates page; workers wake all windows through the runner.

mod check;
mod download;
pub mod fetch;

use filemar_core::control::Control;
use filemar_core::settings::Settings;
use filemar_core::update::{self, PackageKind, Release};
use filemar_platform::{Installation, Platform};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// Repaints every window (set by the runner).
pub type Waker = Box<dyn Fn() + Send + Sync>;

#[derive(Clone, Debug, Default)]
pub enum Phase {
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
pub struct State {
    pub phase: Phase,
    /// Local time of the last finished check ("14:32").
    pub checked_at: Option<String>,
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
    platform: &'static dyn Platform,
    /// How filemar is installed (`None`: a package manager owns it), looked up once.
    installation: Option<Installation>,
    state: Mutex<State>,
    config: Mutex<Config>,
    trigger: Condvar,
    waker: OnceLock<Waker>,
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

pub struct Updater {
    inner: Arc<Inner>,
}

impl Updater {
    pub fn new(platform: &'static dyn Platform, settings: &Settings) -> Self {
        let inner = Arc::new(Inner {
            platform,
            installation: platform.installation(),
            state: Mutex::new(State::default()),
            config: Mutex::new(Config::default()),
            trigger: Condvar::new(),
            waker: OnceLock::new(),
        });
        let updater = Self { inner };
        updater.configure(settings);
        updater
    }

    /// Starts the checking thread and removes leftovers of an earlier update (once, by the runner).
    pub fn start(&self, waker: Waker) {
        if self.inner.waker.set(waker).is_err() {
            return;
        }
        if let Some(inst) = self.inner.installation.clone() {
            let _ = std::thread::Builder::new().name("update-cleanup".into()).spawn(move || {
                // Right after an update the old program may still be locked for a moment (Windows).
                // The plugin host and the plugins that come with filemar are replaced together with the program.
                let host = inst.exe.with_file_name(format!("filemar-plugin-host{}", std::env::consts::EXE_SUFFIX));
                let plugins = update::bundled_plugins_dir(&inst.exe);
                for _ in 0..20 {
                    if update::cleanup(&inst.exe) & update::cleanup(&host) & update::cleanup_tree(&plugins) {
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
    pub fn configure(&self, settings: &Settings) {
        let mut config = self.inner.config.lock().unwrap_or_else(|e| e.into_inner());
        config.enabled = settings.check_for_updates;
        config.sources.clone_from(&settings.update_url);
        config.skipped.clone_from(&settings.skipped_update);
        self.inner.trigger.notify_all();
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.inner.lock()
    }

    /// The program file an update replaces; `None` when a package manager updates filemar.
    pub fn installation(&self) -> Option<&Installation> {
        self.inner.installation.as_ref()
    }

    /// Checks all sources now (also when automatic checks are off, and including a skipped version).
    pub fn check_now(&self) {
        let busy = matches!(self.state().phase, Phase::Checking | Phase::Downloading { .. } | Phase::Ready { .. });
        if busy {
            return;
        }
        self.inner.config.lock().unwrap_or_else(|e| e.into_inner()).manual = true;
        self.inner.trigger.notify_all();
    }

    /// Downloads the available update (or retries a failed download).
    pub fn download(&self) {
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
    pub fn cancel(&self) {
        let mut state = self.state();
        if let Some((_, control)) = state.download.take() {
            control.cancel();
        }
        if let Phase::Downloading { release, .. } = &state.phase {
            state.phase = Phase::Available(release.clone());
        }
    }

    /// Hides the available version from automatic checks (the caller saves the settings).
    pub fn skip(&self, settings: &mut Settings) {
        let mut state = self.state();
        if let Phase::Available(release) = &state.phase {
            settings.skipped_update = release.version.to_string();
            state.phase = Phase::UpToDate;
        }
    }

    /// Program file, the downloaded new one and the companion and plugin files (each with its new file at
    /// `<file>.new`), when an update is ready to be installed.
    pub fn ready(&self) -> Option<(PathBuf, PathBuf, Vec<PathBuf>)> {
        let inst = self.inner.installation.as_ref()?;
        match &self.state().phase {
            Phase::Ready { new_exe, release } => {
                let companions = match inst.kind {
                    update::PackageKind::AppImage => Vec::new(),
                    _ => update::install_targets(&inst.exe, &release.package)
                        .into_iter()
                        .filter_map(|(target, _)| target)
                        .collect(),
                };
                Some((inst.exe.clone(), new_exe.clone(), companions))
            }
            _ => None,
        }
    }

    /// Installing failed; the update can be downloaded again.
    pub fn install_failed(&self, message: String) {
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
        let result = check::run(inner.platform, &sources, inner.package_kind());
        let phase = match result {
            Ok(Some(release)) if manual || release.version.to_string() != skipped => Phase::Available(release),
            Ok(_) => Phase::UpToDate,
            Err(message) => Phase::Failed { message, release: None },
        };
        let mut state = inner.lock();
        state.checked_at = Some(chrono::Local::now().format("%H:%M").to_string());
        state.phase = phase;
        drop(state);
        inner.wake();
    }
}

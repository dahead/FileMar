//! The updater the process keeps (a GPUI global): its checking thread, "Check now", the download and the install's
//! answers.

use super::inner::{Inner, Waker};
use super::state::{Phase, State};
use super::{InstallError, UpdateFailure, check, download};
use filemar_core::settings::Settings;
use filemar_core::update;
use filemar_fs::ids::Pid;
use filemar_fs::time::Timestamp;
use filemar_platform::Installation;
use gpui::{App, Global};
use std::path::PathBuf;
use std::sync::{Arc, MutexGuard};
use std::time::{Duration, Instant};

pub(crate) struct Updater {
    inner: Arc<Inner>,
}

/// A downloaded and checked update, waiting to replace the program.
pub(crate) struct ReadyUpdate {
    /// The running program's file.
    pub(crate) program: PathBuf,
    /// The new program next to it.
    pub(crate) new_program: PathBuf,
    /// How the new program takes the place of the running one.
    pub(crate) swap: update::ProgramSwap,
}

impl Global for Updater {}

impl Updater {
    /// The process's updater (set at the start).
    pub(crate) fn get(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    pub(crate) fn new(settings: &Settings) -> Self {
        let platform = filemar_platform::current();
        let inner = Arc::new(Inner::new(platform.system().installation()));
        let updater = Self { inner };
        updater.configure(settings);
        updater
    }

    /// Starts the checking thread and removes leftovers of earlier updates (once, by the runner): those of filemar
    /// processes that no longer run and those of `replaced`, the process this one replaced (it is quitting).
    pub(crate) fn start(&self, waker: Waker, replaced: Option<Pid>) {
        if !self.inner.set_waker(waker) {
            return;
        }
        if let Some(inst) = self.inner.installation().cloned() {
            filemar_ui_base::worker::detach("update-cleanup", move || {
                // Right after an update the old program may still be locked for a moment (Windows).
                for _ in 0..20 {
                    let runs = |pid| filemar_platform::current().system().process_runs(pid);
                    if update::cleanup(&inst.exe, replaced, runs) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(250));
                }
            });
        }
        let inner = self.inner.clone();
        if let Err(e) = filemar_ui_base::worker::service("update-check", move || check_loop(&inner)) {
            filemar_ui_base::trace::log(&format!("filemar: cannot start the update-check thread: {e}"));
        }
    }

    /// Follows changed settings (automatic checks, sources, skipped version).
    pub(crate) fn configure(&self, settings: &Settings) {
        let mut config = self.inner.config();
        config.enabled = settings.updates.check_for_updates;
        config.sources = settings.updates.sources.to_vec();
        config.skipped = settings.updates.skipped_update;
        self.inner.trigger();
    }

    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        self.inner.lock()
    }

    /// The program file an update replaces; `None` when a package manager updates filemar.
    pub(crate) fn installation(&self) -> Option<&Installation> {
        self.inner.installation()
    }

    /// Checks all sources now (also when automatic checks are off, and including a skipped version).
    pub(crate) fn check_now(&self) {
        let busy = matches!(self.state().phase(), Phase::Checking | Phase::Downloading { .. } | Phase::Ready { .. });
        if busy {
            return;
        }
        self.inner.config().manual = true;
        self.inner.trigger();
    }

    /// Downloads the available update (or retries a failed download).
    pub(crate) fn download(&self) {
        let Some(inst) = self.inner.installation().cloned() else { return };
        let mut state = self.state();
        let release = match state.phase() {
            Phase::Available(release) | Phase::Failed { release: Some(release), .. } => release.clone(),
            _ => return,
        };
        let total = release.package.size;
        let (id, control) = state.start_download(release.clone(), total);
        drop(state);
        let inner = self.inner.clone();
        let started = filemar_ui_base::worker::spawn("update-download", move || {
            download::run(&inner, id, release, inst, control)
        });
        // Without its thread the download does not hang: the update stays available.
        if !started {
            self.state().cancel_download();
        }
        self.inner.wake();
    }

    /// Stops the download; the update stays available.
    pub(crate) fn cancel(&self) {
        self.state().cancel_download();
    }

    /// Hides the available version from automatic checks (the caller saves the settings).
    pub(crate) fn skip(&self, settings: &mut Settings) {
        let mut state = self.state();
        if let Phase::Available(release) = state.phase() {
            settings.updates.skipped_update = Some(release.version);
            state.set_phase(Phase::UpToDate);
        }
    }

    /// The update ready to be installed, if there is one.
    pub(crate) fn ready(&self) -> Option<ReadyUpdate> {
        let installation = self.inner.installation()?;
        let (program, swap) = (installation.exe.clone(), installation.swap);
        match self.state().phase() {
            Phase::Ready { new_exe, .. } => Some(ReadyUpdate { program, new_program: new_exe.clone(), swap }),
            _ => None,
        }
    }

    /// Installing failed; the update can be downloaded again.
    pub(crate) fn install_failed(&self, error: InstallError) {
        let mut state = self.state();
        let release = match state.phase() {
            Phase::Ready { release, .. } => Some(release.clone()),
            _ => None,
        };
        state.set_phase(Phase::Failed { failure: Arc::new(UpdateFailure::Install(error)), release });
    }
}

fn check_loop(inner: &Inner) {
    let mut due = Instant::now() + update::FIRST_CHECK_DELAY;
    let interval = update::CHECK_INTERVAL;
    loop {
        let (manual, sources, skipped) = {
            let mut config = inner.config();
            loop {
                let now = Instant::now();
                if config.manual || (config.enabled && now >= due) {
                    break;
                }
                let wait = if config.enabled { due - now } else { interval };
                config = inner.wait(config, wait);
            }
            let manual = std::mem::take(&mut config.manual);
            (manual, config.sources.clone(), config.skipped)
        };
        due = Instant::now() + interval;
        // An automatic check leaves a found, running or finished update alone.
        let busy = matches!(
            inner.lock().phase(),
            Phase::Available(_) | Phase::Downloading { .. } | Phase::Ready { .. } | Phase::Checking
        );
        if busy && !manual {
            continue;
        }
        inner.set_phase(Phase::Checking);
        let result = check::run(&sources, inner.package_kind(), inner.in_flight());
        let phase = match result {
            Ok(Some(release)) if manual || Some(release.version) != skipped => Phase::Available(release),
            Ok(_) => Phase::UpToDate,
            Err(e) => Phase::Failed { failure: Arc::new(UpdateFailure::Update(e)), release: None },
        };
        let mut state = inner.lock();
        state.checked(Timestamp::now(), phase);
        drop(state);
        inner.wake();
    }
}

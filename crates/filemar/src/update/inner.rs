//! What the updater's threads share: how filemar is installed, the state, the configuration with the trigger that
//! wakes the checking loop, the windows' waker, the download files' lock and the probes in flight.

use super::check::Source;
use super::state::{Phase, State};
use filemar_core::update::{Installation, NoSelfUpdate, PackageKind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

/// Repaints every window (set by the runner).
pub(crate) type Waker = Box<dyn Fn() + Send + Sync>;

/// The sources whose probe has not returned yet. A probe of a dead hard-mounted share may block its thread for good:
/// such a source is not asked again (and counts as unreachable) until it returns, so checks do not pile up threads.
/// Each probe thread keeps a clone to remove its source.
pub(crate) type InFlight = Arc<Mutex<Vec<Source>>>;

#[derive(Default)]
pub(crate) struct Config {
    pub(crate) enabled: bool,
    /// The user's update sources.
    pub(crate) sources: Vec<filemar_core::update::UpdateSource>,
    /// The version automatic checks do not offer.
    pub(crate) skipped: Option<filemar_core::update::Version>,
    /// "Check now" was asked for.
    pub(crate) manual: bool,
}

pub(crate) struct Inner {
    /// The copy an update replaces, or why it cannot be replaced; looked up once.
    installation: Result<Installation, NoSelfUpdate>,
    state: Mutex<State>,
    config: Mutex<Config>,
    trigger: Condvar,
    waker: OnceLock<Waker>,
    /// Held by a download worker for its whole run: this process's `.download-<pid>` and `.new-<pid>` files belong to
    /// one worker at a time (a cancelled one still running would otherwise break or remove the next one's files).
    files: Mutex<()>,
    /// The sources whose probe has not returned yet.
    in_flight: InFlight,
}

impl Inner {
    /// `installation`: the copy an update replaces, or why it cannot be replaced.
    pub(crate) fn new(installation: Result<Installation, NoSelfUpdate>) -> Self {
        Inner {
            installation,
            state: Mutex::new(State::default()),
            config: Mutex::new(Config::default()),
            trigger: Condvar::new(),
            waker: OnceLock::new(),
            files: Mutex::new(()),
            in_flight: InFlight::default(),
        }
    }

    /// The copy an update replaces, or why it cannot be replaced.
    pub(crate) fn installation(&self) -> Result<&Installation, NoSelfUpdate> {
        self.installation.as_ref().map_err(|why| *why)
    }

    /// Sets the windows' waker; false when it was set already (the checking thread runs).
    pub(crate) fn set_waker(&self, waker: Waker) -> bool {
        self.waker.set(waker).is_ok()
    }

    pub(crate) fn config(&self) -> MutexGuard<'_, Config> {
        self.config.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The configuration changed or a check was asked for: the checking loop looks again.
    pub(crate) fn trigger(&self) {
        self.trigger.notify_all();
    }

    /// Waits for [`Self::trigger`] at most `wait`, giving the configuration's guard back.
    pub(crate) fn wait<'a>(&self, config: MutexGuard<'a, Config>, wait: Duration) -> MutexGuard<'a, Config> {
        self.trigger.wait_timeout(config, wait).unwrap_or_else(|e| e.into_inner()).0
    }

    /// The download files' lock, held by a download worker for its whole run.
    pub(crate) fn files(&self) -> MutexGuard<'_, ()> {
        self.files.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The sources whose probe has not returned yet.
    pub(crate) fn in_flight(&self) -> &InFlight {
        &self.in_flight
    }

    pub(crate) fn wake(&self) {
        if let Some(wake) = self.waker.get() {
            wake();
        }
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn set_phase(&self, phase: Phase) {
        self.lock().set_phase(phase);
        self.wake();
    }

    /// The package kind to look for: the installed one, or the usual one of this OS for copies that cannot replace
    /// themselves (they are only told about new versions).
    pub(crate) fn package_kind(&self) -> PackageKind {
        match &self.installation {
            Ok(inst) => inst.kind(),
            Err(_) => filemar_platform::current().capabilities().os.usual_package(),
        }
    }
}

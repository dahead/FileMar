//! Where the update stands: the phase the windows show, the time of the last check, and the running download (its id
//! and control), which only the newest download may change.

use super::UpdateFailure;
use filemar_core::update::Release;
use filemar_fs::control::Control;
use std::path::PathBuf;
use std::sync::Arc;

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
        /// The package's size, if the manifest names it.
        total: Option<u64>,
    },
    /// Downloaded and checked: the new program waits at `new_exe` for the restart.
    Ready {
        release: Release,
        new_exe: PathBuf,
    },
    /// The last check or download failed; `release` is the update that was being downloaded, if any.
    Failed {
        failure: Arc<UpdateFailure>,
        release: Option<Release>,
    },
}

#[derive(Default)]
pub(crate) struct State {
    phase: Phase,
    /// Local time of the last finished check ("14:32").
    checked_at: Option<String>,
    /// Id and control of the running download.
    download: Option<(u64, Control)>,
    next_download: u64,
}

impl State {
    pub(crate) fn phase(&self) -> &Phase {
        &self.phase
    }

    /// Local time of the last finished check ("14:32").
    pub(crate) fn checked_at(&self) -> Option<&str> {
        self.checked_at.as_deref()
    }

    pub(crate) fn set_phase(&mut self, phase: Phase) {
        self.phase = phase;
    }

    /// A check ended at `at` (local time) with `phase`.
    pub(crate) fn checked(&mut self, at: String, phase: Phase) {
        self.checked_at = Some(at);
        self.phase = phase;
    }

    /// A download of `release` starts: its id and the control that stops it; the phase shows its progress.
    pub(crate) fn start_download(&mut self, release: Release, total: Option<u64>) -> (u64, Control) {
        let control = Control::new();
        let id = self.next_download;
        self.next_download += 1;
        self.download = Some((id, control.clone()));
        self.phase = Phase::Downloading { release, done: 0, total };
        (id, control)
    }

    /// Stops the download; the update stays available.
    pub(crate) fn cancel_download(&mut self) {
        if let Some((_, control)) = self.download.take() {
            control.cancel();
        }
        if let Phase::Downloading { release, .. } = &self.phase {
            self.phase = Phase::Available(release.clone());
        }
    }

    /// `done` bytes of download `id`, if it is the current one.
    pub(crate) fn progress(&mut self, id: u64, done: u64) {
        let current = self.download.as_ref().is_some_and(|(d, _)| *d == id);
        if let (true, Phase::Downloading { done: shown, .. }) = (current, &mut self.phase) {
            *shown = done;
        }
    }

    /// Download `id` ended with `phase`; false (and nothing changes) when it is no longer the current one.
    pub(crate) fn finish_download(&mut self, id: u64, phase: Phase) -> bool {
        if self.download.as_ref().is_none_or(|(current, _)| *current != id) {
            return false;
        }
        self.download = None;
        self.phase = phase;
        true
    }
}

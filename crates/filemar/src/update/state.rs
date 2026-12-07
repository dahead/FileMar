//! Where the update stands: the phase the windows show, the time of the last check, and the running download (its id
//! and control), which only the newest download may change.

use super::UpdateFailure;
use filemar_core::update::Release;
use filemar_fs::control::Control;
use filemar_fs::time::Timestamp;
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

/// Which download a worker runs: only the newest one may change the state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DownloadId(u64);

/// The download that runs now.
struct RunningDownload {
    id: DownloadId,
    /// Stops it.
    control: Control,
}

#[derive(Default)]
pub(crate) struct State {
    phase: Phase,
    /// When the last check finished.
    checked_at: Option<Timestamp>,
    download: Option<RunningDownload>,
    next_download: DownloadId,
}

impl State {
    pub(crate) fn phase(&self) -> &Phase {
        &self.phase
    }

    /// When the last check finished.
    pub(crate) fn checked_at(&self) -> Option<Timestamp> {
        self.checked_at
    }

    pub(crate) fn set_phase(&mut self, phase: Phase) {
        self.phase = phase;
    }

    /// A check ended at `at` with `phase`.
    pub(crate) fn checked(&mut self, at: Timestamp, phase: Phase) {
        self.checked_at = Some(at);
        self.phase = phase;
    }

    /// A download of `release` starts: its id and the control that stops it; the phase shows its progress.
    pub(crate) fn start_download(&mut self, release: Release, total: Option<u64>) -> (DownloadId, Control) {
        let control = Control::new();
        let id = self.next_download;
        self.next_download = DownloadId(id.0 + 1);
        self.download = Some(RunningDownload { id, control: control.clone() });
        self.phase = Phase::Downloading { release, done: 0, total };
        (id, control)
    }

    /// Stops the download; the update stays available.
    pub(crate) fn cancel_download(&mut self) {
        if let Some(running) = self.download.take() {
            running.control.cancel();
        }
        if let Phase::Downloading { release, .. } = &self.phase {
            self.phase = Phase::Available(release.clone());
        }
    }

    /// `done` bytes of download `id`, if it is the current one.
    pub(crate) fn progress(&mut self, id: DownloadId, done: u64) {
        let current = self.is_current(id);
        if let (true, Phase::Downloading { done: shown, .. }) = (current, &mut self.phase) {
            *shown = done;
        }
    }

    /// Download `id` ended with `phase`; false (and nothing changes) when it is no longer the current one.
    pub(crate) fn finish_download(&mut self, id: DownloadId, phase: Phase) -> bool {
        if !self.is_current(id) {
            return false;
        }
        self.download = None;
        self.phase = phase;
        true
    }

    fn is_current(&self, id: DownloadId) -> bool {
        self.download.as_ref().is_some_and(|running| running.id == id)
    }
}

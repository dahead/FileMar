//! The hash of the file on a properties page: its state and which run's messages count.

use filemar_fs::control::Control;
use filemar_fs::usage::Digest;
use std::io;

pub(super) enum Hash {
    Idle,
    Running {
        /// Bytes read so far.
        read: u64,
        control: Control,
    },
    Done(Digest),
    /// The file could not be read; worded where it is shown.
    Failed(io::Error),
}

/// One start of a page's hash: a cancelled run may still report after a newer one started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct HashRun(u64);

impl HashRun {
    fn next(self) -> HashRun {
        HashRun(self.0 + 1)
    }
}

/// The hash state with the newest run: only its messages are taken.
pub(super) struct PageHash {
    state: Hash,
    run: HashRun,
}

impl Drop for PageHash {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl PageHash {
    pub(super) fn new() -> Self {
        PageHash { state: Hash::Idle, run: HashRun::default() }
    }

    pub(super) fn state(&self) -> &Hash {
        &self.state
    }

    /// A new run: one still going is stopped, so it neither reads on unseen nor reports into the new one. Returns
    /// the new run and its cancel switch.
    pub(super) fn start(&mut self) -> (HashRun, Control) {
        self.cancel();
        self.run = self.run.next();
        let control = Control::new();
        self.state = Hash::Running { read: 0, control: control.clone() };
        (self.run, control)
    }

    /// Bytes hashed so far by `run`; false when it is an older run's.
    pub(super) fn progress(&mut self, run: HashRun, read: u64) -> bool {
        if run != self.run {
            return false;
        }
        if let Hash::Running { read: progress, .. } = &mut self.state {
            *progress = read;
        }
        true
    }

    /// The result of `run` (a cancel carries `Cancelled`); false when it is an older run's.
    pub(super) fn finish(&mut self, run: HashRun, result: io::Result<Digest>) -> bool {
        if run != self.run {
            return false;
        }
        self.state = match result {
            Ok(digest) => Hash::Done(digest),
            Err(e) if filemar_fs::control::Cancelled::is(&e) => Hash::Idle,
            Err(e) => Hash::Failed(e),
        };
        true
    }

    /// Stops the running hash; its cancel comes back as its result.
    pub(super) fn cancel(&self) {
        if let Hash::Running { control, .. } = &self.state {
            control.cancel();
        }
    }
}

//! The hash of the file on a properties page: its state and which run's messages count.

use filemar_fs::control::Control;
use filemar_fs::usage::Digest;

pub(super) enum Hash {
    Idle,
    /// Bytes read so far, and the cancel switch.
    Running(u64, Control),
    Done(Digest),
    Failed(String),
}

/// The hash state with the run counter: only the newest run's messages are taken (an older, cancelled one may still
/// report).
pub(super) struct PageHash {
    state: Hash,
    run: u64,
}

impl Drop for PageHash {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl PageHash {
    pub(super) fn new() -> Self {
        PageHash { state: Hash::Idle, run: 0 }
    }

    pub(super) fn state(&self) -> &Hash {
        &self.state
    }

    /// A new run: one still going is stopped, so it neither reads on unseen nor reports into the new one. Returns
    /// the new run's number and cancel switch.
    pub(super) fn start(&mut self) -> (u64, Control) {
        self.cancel();
        self.run += 1;
        let control = Control::new();
        self.state = Hash::Running(0, control.clone());
        (self.run, control)
    }

    /// Bytes hashed so far by run `run`; false when it is an older run's.
    pub(super) fn progress(&mut self, run: u64, done: u64) -> bool {
        if run != self.run {
            return false;
        }
        if let Hash::Running(progress, _) = &mut self.state {
            *progress = done;
        }
        true
    }

    /// The result of run `run` (a cancel carries `Cancelled`); false when it is an older run's.
    pub(super) fn finish(&mut self, run: u64, result: std::io::Result<Digest>) -> bool {
        if run != self.run {
            return false;
        }
        self.state = match result {
            Ok(digest) => Hash::Done(digest),
            Err(e) if filemar_fs::control::Cancelled::is(&e) => Hash::Idle,
            Err(e) => Hash::Failed(filemar_i18n::tf!("common.cannot_read_file", e)),
        };
        true
    }

    /// Stops the running hash; its cancel comes back as its result.
    pub(super) fn cancel(&self) {
        if let Hash::Running(_, control) = &self.state {
            control.cancel();
        }
    }
}

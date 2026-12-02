//! An operation's progress as its card shows it: the snapshot taken from its job's counters at each poll, the bar's
//! value gliding towards the reported one, the transfer rate, and when it started and ended.

use super::progress::Glide;
use filemar_fs::transfer::{Phase, Progress, ProgressSnapshot};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The transfer rate is re-measured after this long (longer = calmer numbers).
const RATE_WINDOW: Duration = Duration::from_millis(1000);

pub(crate) struct TaskProgress {
    /// The job's counters (empty ones until the job runs).
    counters: Arc<Progress>,
    snapshot: ProgressSnapshot,
    rate: Rate,
    /// The progress bar's shown value, gliding to the reported one.
    glide: Glide,
    started: Instant,
    finished_at: Option<Instant>,
}

#[derive(Default)]
struct Rate {
    at: Option<(Instant, u64)>,
    bytes_per_sec: f64,
}

impl TaskProgress {
    /// No job yet: empty counters, started now.
    pub(super) fn new() -> Self {
        let counters = Arc::new(Progress::default());
        TaskProgress {
            snapshot: counters.snapshot(),
            counters,
            rate: Rate::default(),
            glide: Glide::default(),
            started: Instant::now(),
            finished_at: None,
        }
    }

    /// The job runs from now on with `counters`.
    pub(super) fn restart(&mut self, counters: &Arc<Progress>) {
        self.counters = counters.clone();
        self.snapshot = counters.snapshot();
        self.started = Instant::now();
        self.rate = Rate::default();
    }

    /// Takes the counters, moves the bar and measures the rate.
    pub(super) fn poll(&mut self, now: Instant) {
        self.snapshot = self.counters.snapshot();
        // While the totals are still counted the fraction means nothing yet (and the bar never moves back).
        if !self.snapshot.indeterminate() {
            self.glide.set(self.snapshot.fraction(), now);
        }
        self.measure_rate(now);
    }

    /// Takes the counters once more (the job has ended).
    pub(super) fn refresh(&mut self) {
        self.snapshot = self.counters.snapshot();
    }

    pub(super) fn finish(&mut self, now: Instant) {
        self.finished_at = Some(now);
    }

    /// Paused time does not count into the rate.
    pub(super) fn restart_rate(&mut self) {
        self.rate.at = None;
    }

    pub(crate) fn snapshot(&self) -> &ProgressSnapshot {
        &self.snapshot
    }

    pub(crate) fn glide(&self) -> &Glide {
        &self.glide
    }

    pub(crate) fn started(&self) -> Instant {
        self.started
    }

    pub(crate) fn finished_at(&self) -> Option<Instant> {
        self.finished_at
    }

    /// How long it ran (until now while it runs).
    pub(crate) fn elapsed(&self) -> Duration {
        self.finished_at.unwrap_or_else(Instant::now).saturating_duration_since(self.started)
    }

    /// Bytes per second while copying and not `paused`, once measured.
    pub(crate) fn rate(&self, paused: bool) -> Option<f64> {
        (self.rate.bytes_per_sec > 0.0 && self.snapshot.phase == Phase::Running && !paused)
            .then_some(self.rate.bytes_per_sec)
    }

    fn measure_rate(&mut self, now: Instant) {
        let done = self.snapshot.done_bytes;
        match self.rate.at {
            Some((at, bytes)) if now.duration_since(at) >= RATE_WINDOW => {
                let secs = now.duration_since(at).as_secs_f64();
                let current = done.saturating_sub(bytes) as f64 / secs;
                // Smooth, but follow real changes within a few seconds.
                self.rate.bytes_per_sec = if self.rate.bytes_per_sec == 0.0 {
                    current
                } else {
                    0.6 * self.rate.bytes_per_sec + 0.4 * current
                };
                self.rate.at = Some((now, done));
            }
            Some(_) => {}
            None => self.rate.at = Some((now, done)),
        }
    }
}

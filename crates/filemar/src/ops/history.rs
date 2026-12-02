//! Finished operations after their card is gone: the jobs view still lists them (newest first, the last
//! [`MAX_HISTORY`]). A task becomes a record when it leaves the operation list (its card expired, was closed or
//! "Remove finished" ran); its errors stay with it, so the jobs view can still show and copy them.

use super::Task;
use super::look::Icon;
use filemar_i18n::t;
use std::collections::VecDeque;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Finished operations kept for the jobs view.
pub(crate) const MAX_HISTORY: usize = 200;

/// Records that keep their comparison's result: one of a 100k-file tree holds every path and hash, so older
/// records keep only its summary.
const KEPT_RESULTS: usize = 3;

/// How a finished operation ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ending {
    Done,
    /// With this many failed items.
    Failed(usize),
    Cancelled,
}

/// A finished operation as the jobs view lists it.
pub(crate) struct JobRecord {
    pub(crate) id: u64,
    pub(crate) icon: Icon,
    /// What it did ("Copied 3 items to “Backup”"; a cancelled one keeps its running title).
    pub(crate) title: String,
    /// Where it worked (the tooltip).
    pub(crate) detail: String,
    pub(crate) ending: Ending,
    /// When it ended (Unix seconds).
    pub(crate) ended: i64,
    pub(crate) took: Duration,
    pub(crate) bytes: u64,
    /// Its errors as "path: message" lines.
    pub(crate) errors_text: String,
    /// A comparison's result ("Details…" shows it); only the newest [`KEPT_RESULTS`] records keep it.
    pub(crate) compare: Option<crate::compared::SharedResult>,
    /// The comparison's one-line summary, kept after the result went.
    pub(crate) compare_summary: Option<gpui::SharedString>,
}

impl JobRecord {
    /// The record of the finished `task`.
    pub(crate) fn of(task: &Task, now: Instant) -> JobRecord {
        let ending = match task.error_count() {
            _ if task.is_cancelled() => Ending::Cancelled,
            0 => Ending::Done,
            n => Ending::Failed(n),
        };
        let text = task.text();
        let title = if task.is_cancelled() { &text.running } else { task.title() };
        JobRecord {
            id: task.id(),
            icon: text.icon,
            title: title.to_owned(),
            detail: text.detail.clone(),
            ending,
            ended: ended_at(task.progress().finished_at().unwrap_or(now), now),
            took: task.progress().elapsed(),
            bytes: task.progress().snapshot().done_bytes,
            errors_text: task.ended().map(|e| e.errors_text.clone()).unwrap_or_default(),
            compare: task.compare_result().and(text.compare.clone()),
            compare_summary: task.compare_result().map(|r| crate::compared::summary(r).into()),
        }
    }

    /// "Done", "3 items failed", "Cancelled".
    pub(crate) fn ending_text(&self) -> String {
        match self.ending {
            Ending::Done => t("jobs.done").to_owned(),
            Ending::Failed(n) => filemar_i18n::tn!("ops.items_failed", n),
            Ending::Cancelled => t("common.cancelled").to_owned(),
        }
    }
}

/// The wall-clock time (Unix seconds) of the instant `at`.
fn ended_at(at: Instant, now: Instant) -> i64 {
    let ago = now.saturating_duration_since(at);
    let wall = SystemTime::now().checked_sub(ago).unwrap_or(UNIX_EPOCH);
    wall.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// The finished operations the jobs view lists, newest first.
#[derive(Default)]
pub(crate) struct OpHistory(VecDeque<JobRecord>);

impl OpHistory {
    /// Adds `record` as the newest; the oldest goes beyond [`MAX_HISTORY`], and only the newest [`KEPT_RESULTS`] keep
    /// their comparison's result.
    pub(super) fn push(&mut self, record: JobRecord) {
        let history = &mut self.0;
        if history.len() >= MAX_HISTORY {
            history.pop_back();
        }
        history.push_front(record);
        history.iter_mut().filter(|r| r.compare.is_some()).skip(KEPT_RESULTS).for_each(|r| r.compare = None);
    }

    pub(super) fn clear(&mut self) {
        self.0.clear();
    }

    /// The records, newest first.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &JobRecord> {
        self.0.iter()
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

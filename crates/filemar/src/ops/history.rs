//! Finished operations after their card is gone: the jobs view still lists them (newest first, the last
//! [`MAX_HISTORY`]). A task becomes a record when it leaves the operation list (its card expired, was closed or
//! "Remove finished" ran); its errors stay with it, so the jobs view can still show and copy them.

use super::Task;
use super::look::Icon;
use filemar_fs::time::Timestamp;
use filemar_fs::transfer::JobId;
use filemar_i18n::t;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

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
    pub(crate) id: JobId,
    pub(crate) icon: Icon,
    /// What it did ("Copied 3 items to “Backup”"; a cancelled one keeps its running title).
    pub(crate) title: String,
    /// Where it worked (the tooltip).
    pub(crate) detail: String,
    pub(crate) ending: Ending,
    /// When it ended.
    pub(crate) ended: Timestamp,
    pub(crate) took: Duration,
    /// The bytes it moved (`None`: none, as for a deletion).
    pub(crate) bytes: Option<u64>,
    /// Its errors as "path: message" lines (`None`: none failed).
    pub(crate) errors_text: Option<String>,
    /// What a comparison found.
    pub(crate) compare: Option<CompareOutcome>,
}

/// What the record of a comparison keeps of its result.
pub(crate) enum CompareOutcome {
    /// The result ("Details…" shows it) and its one-line summary; only the newest [`KEPT_RESULTS`] records keep it.
    Kept {
        #[expect(dead_code, reason = "held only: the registry of results finds it by the job's id while it lives")]
        result: crate::compared::SharedResult,
        summary: gpui::SharedString,
    },
    /// The summary alone, after the result went.
    Summary(gpui::SharedString),
}

impl CompareOutcome {
    pub(crate) fn summary(&self) -> &gpui::SharedString {
        match self {
            CompareOutcome::Kept { summary, .. } | CompareOutcome::Summary(summary) => summary,
        }
    }

    /// Whether the result is still there to show.
    pub(crate) fn has_result(&self) -> bool {
        matches!(self, CompareOutcome::Kept { .. })
    }

    /// Lets the result go, keeping the summary.
    fn drop_result(&mut self) {
        if let CompareOutcome::Kept { summary, .. } = self {
            *self = CompareOutcome::Summary(summary.clone());
        }
    }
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
        let compare = task.compare_result().map(|r| {
            let summary = crate::compared::summary(r).into();
            match &text.compare {
                Some(result) => CompareOutcome::Kept { result: result.clone(), summary },
                None => CompareOutcome::Summary(summary),
            }
        });
        let done_bytes = task.progress().snapshot().done_bytes;
        JobRecord {
            id: task.id(),
            icon: text.icon,
            title: title.to_owned(),
            detail: text.detail.clone(),
            ending,
            ended: ended_at(task.progress().finished_at().unwrap_or(now), now),
            took: task.progress().elapsed(),
            bytes: (done_bytes > 0).then_some(done_bytes),
            errors_text: task.ended().filter(|e| !e.outcome.errors.is_empty()).map(|e| e.errors_text.clone()),
            compare,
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

/// The wall-clock time of the instant `at`.
fn ended_at(at: Instant, now: Instant) -> Timestamp {
    let wall = Timestamp::now();
    wall.checked_sub(now.saturating_duration_since(at)).unwrap_or(wall)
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
        let kept = history.iter_mut().filter_map(|r| r.compare.as_mut()).filter(|c| c.has_result());
        kept.skip(KEPT_RESULTS).for_each(CompareOutcome::drop_result);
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

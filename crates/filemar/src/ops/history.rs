//! Finished operations after their card is gone: the jobs view still lists them (newest first, the last
//! [`MAX_HISTORY`]). A task becomes a record when it leaves the operation list (its card expired, was closed or
//! "Remove finished" ran); its errors stay with it, so the jobs view can still show and copy them.

use super::look::Icon;
use super::{Operations, Task};
use filemar_core::i18n::t;
use std::collections::VecDeque;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Finished operations kept for the jobs view.
pub const MAX_HISTORY: usize = 200;

/// Records that keep their comparison's result: one of a 100k-file tree holds every path and hash, so older
/// records keep only its summary.
const KEPT_RESULTS: usize = 3;

/// How a finished operation ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    Done,
    /// With this many failed items.
    Failed(usize),
    Cancelled,
}

/// A finished operation as the jobs view lists it.
pub struct JobRecord {
    pub id: u64,
    pub icon: Icon,
    /// What it did ("Copied 3 items to “Backup”"; a cancelled one keeps its running title).
    pub title: String,
    /// Where it worked (the tooltip).
    pub detail: String,
    pub ending: Ending,
    /// When it ended (Unix seconds).
    pub ended: i64,
    pub took: Duration,
    pub bytes: u64,
    /// Its errors as "path: message" lines.
    pub errors_text: String,
    /// A comparison's result ("Details…" shows it); only the newest [`KEPT_RESULTS`] records keep it.
    pub compare: Option<crate::compared::SharedResult>,
    /// The comparison's one-line summary, kept after the result went.
    pub compare_summary: Option<gpui::SharedString>,
}

impl JobRecord {
    /// The record of the finished `task`.
    pub fn of(task: &Task, now: Instant) -> JobRecord {
        let ending = match task.error_count() {
            _ if task.is_cancelled() => Ending::Cancelled,
            0 => Ending::Done,
            n => Ending::Failed(n),
        };
        let title = if task.is_cancelled() { task.running_title() } else { task.title() };
        JobRecord {
            id: task.id,
            icon: task.icon,
            title: title.to_owned(),
            detail: task.detail.clone(),
            ending,
            ended: ended_at(task.finished_at.unwrap_or(now), now),
            took: task.elapsed(),
            bytes: task.snapshot.done_bytes,
            errors_text: task.errors_text.clone(),
            compare: task.compare_result().and(task.compare.clone()),
            compare_summary: task.compare_result().map(|r| crate::compared::summary(r).into()),
        }
    }

    /// "Done", "3 items failed", "Cancelled".
    pub fn ending_text(&self) -> String {
        match self.ending {
            Ending::Done => t("jobs.done").to_owned(),
            Ending::Failed(n) => filemar_core::tn!("ops.items_failed", n),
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

impl Operations {
    /// Removes the tasks `gone` picks; finished ones are kept as records for the jobs view.
    pub(super) fn retire(&mut self, mut gone: impl FnMut(&Task) -> bool) {
        let now = Instant::now();
        let history = &mut self.history;
        self.tasks.retain(|task| {
            if !gone(task) {
                return true;
            }
            if task.is_finished() {
                push(history, JobRecord::of(task, now));
            }
            false
        });
    }

    /// "Remove finished" of the jobs view: finished operations and the records go.
    pub fn clear_finished(&mut self) {
        self.retire(Task::is_finished);
        self.history.clear();
    }
}

fn push(history: &mut VecDeque<JobRecord>, record: JobRecord) {
    if history.len() >= MAX_HISTORY {
        history.pop_back();
    }
    history.push_front(record);
    history.iter_mut().filter(|r| r.compare.is_some()).skip(KEPT_RESULTS).for_each(|r| r.compare = None);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, OnceLock};

    fn record(id: u64, compare: bool) -> JobRecord {
        JobRecord {
            id,
            icon: Icon::Copy,
            title: String::new(),
            detail: String::new(),
            ending: Ending::Done,
            ended: 0,
            took: Duration::ZERO,
            bytes: 0,
            errors_text: String::new(),
            compare: compare.then(|| Arc::new(OnceLock::new())),
            compare_summary: compare.then(|| "summary".into()),
        }
    }

    #[test]
    fn only_the_newest_records_keep_their_compare_result() {
        let mut history = VecDeque::new();
        for id in 0..10 {
            push(&mut history, record(id, id % 2 == 0));
        }
        let kept: Vec<u64> = history.iter().filter(|r| r.compare.is_some()).map(|r| r.id).collect();
        assert_eq!(kept, [8, 6, 4]);
        assert!(history.iter().filter(|r| r.id % 2 == 0).all(|r| r.compare_summary.is_some()));
    }
}

//! Jobs (API 0.9) that the supervisor routes: a request to a plugin about its virtual file systems whose answer
//! may come later ([`JobMsg`]), tied to its call number (the job). A job has no call timeout once it is pending;
//! it ends with its last answer, when filemar cancels it, or without one when its plugin stops.

use crate::protocol::{CallId, JobProgress, PluginKey, Provided};
use std::collections::HashMap;
use std::sync::mpsc::Sender;

/// What a job hears, in order: the plugin's answer to the request, then – after [`Provided::Pending`] – its later
/// answers and its progress.
#[derive(Debug, PartialEq)]
pub enum JobMsg {
    /// The answer to the request; `None`: nothing (the plugin handed over nothing, is not running, failed or broke
    /// the limits).
    Answer(Option<Provided>),
    /// An answer of a pending job; `done`: nothing follows.
    Later { data: Option<Provided>, done: bool },
    /// How far a pending job is.
    Progress(JobProgress),
}

/// What filemar tells the plugin about one of its jobs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobControl {
    /// filemar no longer waits for the answer: later answers are dropped.
    Cancel,
    /// The user paused / resumed it (no job offers Pause yet).
    Pause,
    Resume,
}

struct Job {
    plugin: PluginKey,
    tx: Sender<JobMsg>,
}

/// The jobs in flight. Dropping one (or all, when the host is lost) closes its channel: its reader sees the end.
#[derive(Default)]
pub(super) struct Jobs {
    map: HashMap<CallId, Job>,
}

impl Jobs {
    pub fn start(&mut self, call: CallId, plugin: PluginKey, tx: Sender<JobMsg>) {
        self.map.insert(call, Job { plugin, tx });
    }

    /// The plugin answered `call`; false when it is no job. A job stays open after [`Provided::Pending`].
    pub fn answer(&mut self, call: CallId, data: Option<Provided>) -> bool {
        let Some(job) = self.map.get(&call) else { return false };
        let pending = data == Some(Provided::Pending);
        if job.tx.send(JobMsg::Answer(data)).is_err() || !pending {
            self.map.remove(&call);
        }
        true
    }

    /// A later answer of `plugin`'s job (another plugin cannot answer it).
    pub fn later(&mut self, plugin: PluginKey, job: CallId, data: Option<Provided>, done: bool) {
        let Some(found) = self.map.get(&job).filter(|j| j.plugin == plugin) else { return };
        if found.tx.send(JobMsg::Later { data, done }).is_err() || done {
            self.map.remove(&job);
        }
    }

    /// Progress of `plugin`'s job.
    pub fn progress(&mut self, plugin: PluginKey, job: CallId, progress: JobProgress) {
        let Some(found) = self.map.get(&job).filter(|j| j.plugin == plugin) else { return };
        if found.tx.send(JobMsg::Progress(progress)).is_err() {
            self.map.remove(&job);
        }
    }

    /// The plugin of the job `call`, which is forgotten when `forget`.
    pub fn plugin(&mut self, call: CallId, forget: bool) -> Option<PluginKey> {
        if forget { self.map.remove(&call).map(|j| j.plugin) } else { self.map.get(&call).map(|j| j.plugin) }
    }

    /// The plugin is gone: its jobs end without an answer.
    pub fn drop_plugin(&mut self, plugin: PluginKey) {
        self.map.retain(|_, j| j.plugin != plugin);
    }

    pub fn clear(&mut self) {
        self.map.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn a_pending_job_gets_its_answers_and_progress_until_the_last() {
        let (tx, rx) = channel();
        let mut jobs = Jobs::default();
        jobs.start(5, 1, tx);
        assert!(jobs.answer(5, Some(Provided::Pending)));
        jobs.later(2, 5, Some(Provided::Pending), false);
        jobs.later(1, 5, Some(Provided::Entries(Box::default())), false);
        jobs.progress(1, 5, JobProgress { fraction: 0.5, ..JobProgress::default() });
        assert_eq!(jobs.plugin(5, false), Some(1));
        jobs.later(1, 5, Some(Provided::Error("gone".into())), true);
        jobs.later(1, 5, Some(Provided::Entries(Box::default())), true);
        let got: Vec<JobMsg> = rx.try_iter().collect();
        assert_eq!(got.len(), 4, "{got:?}");
        assert_eq!(got[3], JobMsg::Later { data: Some(Provided::Error("gone".into())), done: true });
        assert!(!jobs.answer(5, None));
        assert_eq!(jobs.plugin(5, true), None);
    }

    #[test]
    fn the_jobs_of_a_plugin_that_stopped_end_without_an_answer() {
        let (tx, rx) = channel();
        let mut jobs = Jobs::default();
        jobs.start(7, 3, tx);
        jobs.answer(7, Some(Provided::Pending));
        jobs.drop_plugin(3);
        assert_eq!(rx.try_iter().count(), 1);
        assert!(rx.recv().is_err());
    }
}

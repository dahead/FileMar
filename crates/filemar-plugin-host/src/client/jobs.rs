//! Jobs (API 0.9) that the supervisor routes: a request to a plugin about a node ([`crate::protocol::Ask`]),
//! tied to its call number. The plugin answers a job when it likes; a job ends with its last answer, when filemar
//! cancels it, or without one when its plugin stops.

use crate::protocol::{Answer, CallId, JobProgress, PluginKey};
use std::collections::HashMap;
use std::sync::mpsc::Sender;

/// What a job hears, in order.
#[derive(Debug, PartialEq)]
pub enum JobMsg {
    /// An answer of the plugin; `done`: nothing follows. `None`: the plugin does not answer the request (it is
    /// not running, has no function for it, refused or failed), and nothing follows.
    Answer { answer: Option<Answer>, done: bool },
    /// How far the job is.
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

    /// The plugin does not answer the request of `call`.
    pub fn refused(&mut self, call: CallId) {
        if let Some(job) = self.map.remove(&call) {
            let _ = job.tx.send(JobMsg::Answer { answer: None, done: true });
        }
    }

    /// An answer of `plugin` to its job (another plugin cannot answer it).
    pub fn answer(&mut self, plugin: PluginKey, job: CallId, answer: Answer, done: bool) {
        let Some(found) = self.map.get(&job).filter(|j| j.plugin == plugin) else { return };
        if found.tx.send(JobMsg::Answer { answer: Some(answer), done }).is_err() || done {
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
    fn a_job_gets_its_answers_and_progress_until_the_last() {
        let (tx, rx) = channel();
        let mut jobs = Jobs::default();
        jobs.start(5, 1, tx);
        jobs.answer(2, 5, Answer::Done, true);
        jobs.answer(1, 5, Answer::Nodes(Box::default()), false);
        jobs.progress(1, 5, JobProgress { fraction: 0.5, ..JobProgress::default() });
        assert_eq!(jobs.plugin(5, false), Some(1));
        jobs.answer(1, 5, Answer::Error("gone".into()), true);
        jobs.answer(1, 5, Answer::Nodes(Box::default()), true);
        jobs.refused(5);
        let got: Vec<JobMsg> = rx.try_iter().collect();
        assert_eq!(got.len(), 3, "{got:?}");
        assert_eq!(got[2], JobMsg::Answer { answer: Some(Answer::Error("gone".into())), done: true });
        assert_eq!(jobs.plugin(5, true), None);
    }

    #[test]
    fn a_refused_job_and_the_jobs_of_a_stopped_plugin_end_without_an_answer() {
        let (tx, rx) = channel();
        let mut jobs = Jobs::default();
        jobs.start(7, 3, tx);
        jobs.refused(7);
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [JobMsg::Answer { answer: None, done: true }]);
        let (tx, rx) = channel();
        jobs.start(8, 3, tx);
        jobs.drop_plugin(3);
        assert!(rx.recv().is_err());
    }
}

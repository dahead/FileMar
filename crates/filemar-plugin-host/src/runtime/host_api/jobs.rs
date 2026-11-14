//! API 0.9: jobs – requests to a plugin about its virtual file systems whose answer may come later
//! (`job_answer`), with progress (`job_progress`). Each job has a topic, which decides the kinds of answer it takes.

use super::{HostContext, context, lock, status, text};
use crate::protocol::{FromHost, JobProgress, LogLevel, ProvideRequest, Provided};
use filemar_plugin_api::abi::{
    FmProvided, FmStatus, FmStr, PROVIDE_LEVEL, PROVIDE_READ, PROVIDE_RESOLVE, PROVIDE_STAT, PROVIDE_WRITE,
    PROVIDER_FOLDER,
};
use std::ffi::c_void;

/// What a job asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobTopic {
    /// The entries of a level: any number of batches, a message or an error.
    Entries,
    /// The description of a chain: one answer, also "nothing".
    Level,
    /// The chain a typed address names: one answer.
    Resolve,
    /// The metadata of one entry: one answer with that entry.
    Stat,
    /// Bytes of an entry: one answer.
    Read,
    /// Bytes written into an entry: one answer.
    Write,
    /// A provider asked about an entry: one answer of the provider's kinds.
    Other,
}

impl JobTopic {
    /// The topic of `request`.
    pub fn of(request: &ProvideRequest) -> JobTopic {
        match (request.kind, request.reason) {
            (PROVIDER_FOLDER, PROVIDE_LEVEL) => JobTopic::Level,
            (PROVIDER_FOLDER, PROVIDE_RESOLVE) => JobTopic::Resolve,
            (PROVIDER_FOLDER, PROVIDE_STAT) => JobTopic::Stat,
            (PROVIDER_FOLDER, PROVIDE_READ) => JobTopic::Read,
            (PROVIDER_FOLDER, PROVIDE_WRITE) => JobTopic::Write,
            (PROVIDER_FOLDER, _) => JobTopic::Entries,
            _ => JobTopic::Other,
        }
    }

    /// Whether `data` answers the topic, and whether it ends the job even without `done`.
    fn takes(self, data: Option<&Provided>, done: bool) -> Option<bool> {
        let once = |fits: bool| (fits && done).then_some(true);
        match (self, data) {
            (_, Some(Provided::Pending)) => None,
            (_, Some(Provided::Error(_))) | (JobTopic::Entries, Some(Provided::Message { .. })) => Some(true),
            (JobTopic::Entries, Some(Provided::Entries(_))) => Some(done),
            (JobTopic::Entries, _) => None,
            (JobTopic::Level, data) => once(matches!(data, None | Some(Provided::Level(_)))),
            (JobTopic::Resolve, data) => once(matches!(data, Some(Provided::Path(_)))),
            (JobTopic::Stat, data) => once(matches!(data, Some(Provided::Entries(e)) if e.len() == 1)),
            (JobTopic::Read, data) => once(matches!(data, Some(Provided::Bytes { .. }))),
            (JobTopic::Write, data) => once(matches!(data, Some(Provided::Saved))),
            (JobTopic::Other, data) => {
                let vfs = matches!(
                    data,
                    Some(
                        Provided::Entries(_)
                            | Provided::Level(_)
                            | Provided::Path(_)
                            | Provided::Message { .. }
                            | Provided::Bytes { .. }
                    )
                );
                once(!vfs)
            }
        }
    }
}

impl HostContext {
    /// A request may answer later: answers and progress of `job` are taken until it is done or cancelled.
    pub fn open_job(&self, job: u64, topic: JobTopic) {
        lock(&self.jobs).insert(job, topic);
    }

    /// The job is done or filemar no longer waits for it.
    pub fn close_job(&self, job: u64) {
        lock(&self.jobs).remove(&job);
    }
}

pub(super) unsafe extern "C" fn job_answer(
    host: *mut c_void,
    job: u64,
    answer: *const FmProvided,
    done: u32,
) -> FmStatus {
    // SAFETY: our pointer and an answer valid for the call (ABI contract).
    status(unsafe {
        (|| {
            let ctx = context(host);
            let data = crate::runtime::provide::copy(answer).map_err(|e| {
                ctx.log(LogLevel::Error, format!("answer of job {job}: {e}"));
                FmStatus::INVALID_ARGUMENT
            })?;
            // The lock is held until the answer is queued: answers of one job leave in the order they were taken.
            let mut jobs = lock(&ctx.jobs);
            let topic = *jobs.get(&job).ok_or(FmStatus::NOT_FOUND)?;
            let ends = topic.takes(data.as_ref(), done != 0).ok_or(FmStatus::INVALID_ARGUMENT)?;
            if ends {
                jobs.remove(&job);
            }
            ctx.send(FromHost::JobAnswer { plugin: ctx.plugin, job, data, done: ends });
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn job_progress(
    host: *mut c_void,
    job: u64,
    fraction: f64,
    done: u64,
    total: u64,
    item: FmStr,
) -> FmStatus {
    // SAFETY: our pointer and a borrowed string (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, item) = (context(host), text(item)?);
            if !lock(&ctx.jobs).contains_key(&job) {
                return Err(FmStatus::NOT_FOUND);
            }
            let fraction = if fraction.is_finite() && fraction >= 0.0 { fraction.min(1.0) } else { -1.0 };
            let progress = JobProgress { fraction, done, total, item: item.to_owned() };
            ctx.send(FromHost::JobProgress { plugin: ctx.plugin, job, progress });
            Ok(())
        })()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_topic_takes_its_answers_only() {
        let entries = Provided::Entries(Box::default());
        let level = Provided::Level(Box::default());
        let path = Provided::Path(Vec::new());
        let error = Provided::Error("gone".into());
        assert_eq!(JobTopic::Entries.takes(Some(&entries), false), Some(false));
        assert_eq!(JobTopic::Entries.takes(Some(&entries), true), Some(true));
        assert_eq!(JobTopic::Entries.takes(Some(&error), false), Some(true));
        assert_eq!(JobTopic::Entries.takes(Some(&level), true), None);
        assert_eq!(JobTopic::Entries.takes(None, true), None);
        assert_eq!(JobTopic::Level.takes(Some(&level), true), Some(true));
        assert_eq!(JobTopic::Level.takes(None, true), Some(true));
        assert_eq!(JobTopic::Level.takes(Some(&level), false), None);
        assert_eq!(JobTopic::Level.takes(Some(&entries), true), None);
        assert_eq!(JobTopic::Resolve.takes(Some(&path), true), Some(true));
        assert_eq!(JobTopic::Resolve.takes(None, true), None);
        let bytes = Provided::Bytes { bytes: vec![1].into(), end: true };
        let mut one = crate::protocol::EntryList::default();
        one.push(crate::protocol::EntryParts { id: "x", ..Default::default() }, []);
        let one = Provided::Entries(Box::new(one));
        assert_eq!(JobTopic::Stat.takes(Some(&one), true), Some(true));
        assert_eq!(JobTopic::Stat.takes(Some(&entries), true), None);
        assert_eq!(JobTopic::Read.takes(Some(&bytes), true), Some(true));
        assert_eq!(JobTopic::Read.takes(Some(&bytes), false), None);
        assert_eq!(JobTopic::Read.takes(Some(&Provided::Saved), true), None);
        assert_eq!(JobTopic::Write.takes(Some(&Provided::Saved), true), Some(true));
        assert_eq!(JobTopic::Write.takes(Some(&bytes), true), None);
        assert_eq!(JobTopic::Write.takes(Some(&error), true), Some(true));
        assert_eq!(JobTopic::Other.takes(Some(&bytes), true), None);
        assert_eq!(JobTopic::Other.takes(Some(&Provided::Saved), true), Some(true));
        assert_eq!(JobTopic::Other.takes(Some(&path), true), None);
        assert_eq!(JobTopic::Other.takes(Some(&Provided::Pending), true), None);
    }
}

//! API 0.9: jobs – the requests about nodes and files a plugin answers with the answer functions here and in
//! `file_answers`, during the request's call or later, and whose progress it reports. Each job takes the answers
//! of its request only.

use super::{HostContext, context, lock, status, text};
use crate::protocol::{Action, Address, Answer, AskWhat, FileAsk, FromHost, JobProgress, LogLevel, MAX_FRAME};
use crate::runtime::nodes;
use filemar_plugin_api::abi::{FmAddress, FmDescription, FmNode, FmStatus, FmStr, STREAM_CHUNK_MAX};
use std::ffi::c_void;

/// What a job asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobTopic {
    /// The children of a container: nodes in any number of batches, or a message.
    Children,
    /// What a node says about itself.
    Describe,
    /// The node a typed address names.
    Resolve,
    /// One node as it is now.
    Stat,
    /// Bytes of what a node holds.
    Read,
    /// Bytes taken into a node.
    Write,
    /// An operation on nodes that ends without a result: activate, delete, transfer.
    Operation,
    /// The nodes that match a search: nodes in any number of batches.
    Search,
    /// An operation that ends with a node: the renamed one, the created one.
    Named,
    /// The icon of a file type.
    Icon,
    /// The thumbnail of a file.
    Thumbnail,
    /// The preview of a file: an image or a document.
    Preview,
    /// The rows of a Properties section.
    Properties,
    /// What a file's tab shows: a text or a document.
    Viewer,
    /// The text of a file's tab written.
    Save,
}

impl JobTopic {
    /// The topic of a request.
    pub fn of(what: &AskWhat) -> JobTopic {
        match what {
            AskWhat::Children { .. } => JobTopic::Children,
            AskWhat::Describe => JobTopic::Describe,
            AskWhat::Resolve { .. } => JobTopic::Resolve,
            AskWhat::Stat => JobTopic::Stat,
            AskWhat::Read { .. } => JobTopic::Read,
            AskWhat::Write { .. } => JobTopic::Write,
            AskWhat::Activate { .. } | AskWhat::Delete { .. } | AskWhat::Transfer { .. } => JobTopic::Operation,
            AskWhat::Search { .. } => JobTopic::Search,
            AskWhat::Rename { .. } | AskWhat::Create { .. } => JobTopic::Named,
        }
    }

    /// The topic of a request about a file.
    pub fn of_file(ask: &FileAsk) -> JobTopic {
        match ask {
            FileAsk::Icon { .. } => JobTopic::Icon,
            FileAsk::Thumbnail { .. } => JobTopic::Thumbnail,
            FileAsk::Preview { .. } => JobTopic::Preview,
            FileAsk::Properties { .. } => JobTopic::Properties,
            FileAsk::Viewer { .. } => JobTopic::Viewer,
            FileAsk::Save { .. } => JobTopic::Save,
        }
    }

    /// Whether `answer` answers the topic (`None`: it does not), and whether it ends the job; `done`: the plugin
    /// says nothing follows.
    fn takes(self, answer: &Answer, done: bool) -> Option<bool> {
        match (self, answer) {
            (_, Answer::Error(_)) | (JobTopic::Children, Answer::Message { .. }) => Some(true),
            (JobTopic::Children | JobTopic::Search, Answer::Nodes(_)) => Some(done),
            (JobTopic::Stat, Answer::Nodes(nodes)) => (nodes.len() == 1).then_some(true),
            (JobTopic::Describe, Answer::Description(_))
            | (JobTopic::Resolve | JobTopic::Named, Answer::Address(_))
            | (JobTopic::Read, Answer::Bytes { .. })
            | (JobTopic::Write | JobTopic::Save | JobTopic::Operation, Answer::Done)
            | (JobTopic::Icon | JobTopic::Thumbnail | JobTopic::Preview, Answer::Image { .. })
            | (JobTopic::Preview | JobTopic::Viewer, Answer::Document { .. })
            | (JobTopic::Properties, Answer::Rows(_))
            | (JobTopic::Viewer, Answer::Text(_)) => Some(true),
            _ => None,
        }
    }
}

/// Largest answer sent: a frame minus room for the message around it.
const MAX_ANSWER: usize = MAX_FRAME as usize - (64 << 10);

impl HostContext {
    /// A request was handed to the plugin: answers and progress of `job` are taken until it is done or cancelled.
    pub fn open_job(&self, job: u64, topic: JobTopic) {
        lock(&self.jobs).insert(job, topic);
    }

    /// The job is done or filemar no longer waits for it.
    pub fn close_job(&self, job: u64) {
        lock(&self.jobs).remove(&job);
    }

    /// The host's own answer to `job` (a request the plugin has no function for); true when it was sent.
    pub fn answer(&self, job: u64, answer: Answer) -> bool {
        self.take_answer(job, answer, true) == Ok(())
    }

    /// Sends `answer` for `job` if the job's request takes it.
    fn take_answer(&self, job: u64, answer: Answer, done: bool) -> Result<(), FmStatus> {
        if answer.wire_size() > MAX_ANSWER {
            self.log(LogLevel::Error, format!("answer of job {job}: larger than {} MB", MAX_FRAME >> 20));
            return Err(FmStatus::INVALID_ARGUMENT);
        }
        // The lock is held until the answer is queued: answers of one job leave in the order they were taken.
        let mut jobs = lock(&self.jobs);
        let topic = *jobs.get(&job).ok_or(FmStatus::NOT_FOUND)?;
        let ends = topic.takes(&answer, done).ok_or(FmStatus::INVALID_ARGUMENT)?;
        if ends {
            jobs.remove(&job);
        }
        self.send(FromHost::JobAnswer { plugin: self.plugin, job, answer, done: ends });
        Ok(())
    }

    /// Takes the answer `make` copies out of the plugin's memory; what it refuses is logged.
    pub(super) fn copied_answer(
        &self,
        job: u64,
        done: bool,
        make: impl FnOnce() -> Result<Answer, String>,
    ) -> FmStatus {
        status(
            make()
                .map_err(|e| {
                    self.log(LogLevel::Error, format!("answer of job {job}: {e}"));
                    FmStatus::INVALID_ARGUMENT
                })
                .and_then(|answer| self.take_answer(job, answer, done)),
        )
    }
}

pub(super) unsafe extern "C" fn answer_nodes(
    host: *mut c_void,
    job: u64,
    list: *const FmNode,
    count: usize,
    done: u32,
) -> FmStatus {
    // SAFETY: our pointer and nodes valid for the call (ABI contract).
    let ctx = unsafe { context(host) };
    ctx.copied_answer(job, done != 0, || {
        // SAFETY: as above.
        unsafe { nodes::copy_nodes(list, count, &|id| ctx.container(id)) }.map(|n| Answer::Nodes(Box::new(n)))
    })
}

pub(super) unsafe extern "C" fn answer_message(
    host: *mut c_void,
    job: u64,
    message: FmStr,
    command: FmStr,
) -> FmStatus {
    // SAFETY: our pointer and borrowed strings (ABI contract).
    let (ctx, message, command) = unsafe { (context(host), message.as_str(), command.as_str()) };
    ctx.copied_answer(job, true, || {
        let (text, command) = (message.map_err(|_| "text is not UTF-8")?, command.map_err(|_| "text is not UTF-8")?);
        if !command.is_empty() && !crate::valid_id(command) {
            return Err(format!("malformed command id {command:?}"));
        }
        Ok(Answer::Message { text: text.to_owned(), command: command.to_owned() })
    })
}

pub(super) unsafe extern "C" fn answer_description(
    host: *mut c_void,
    job: u64,
    description: *const FmDescription,
) -> FmStatus {
    // SAFETY: our pointer and a description valid for the call (ABI contract).
    let ctx = unsafe { context(host) };
    // SAFETY: as above.
    ctx.copied_answer(job, true, || {
        unsafe { nodes::copy_description(description) }.map(|d| Answer::Description(Box::new(d)))
    })
}

pub(super) unsafe extern "C" fn answer_address(host: *mut c_void, job: u64, address: *const FmAddress) -> FmStatus {
    // SAFETY: our pointer and an address valid for the call (ABI contract).
    let ctx = unsafe { context(host) };
    ctx.copied_answer(job, true, || {
        // SAFETY: as above.
        let (root, chain) = unsafe { super::node::address(ctx, address) }.map_err(|_| "no address of this plugin")?;
        Ok(Answer::Address(Address { root, chain }))
    })
}

pub(super) unsafe extern "C" fn answer_bytes(
    host: *mut c_void,
    job: u64,
    bytes: *const u8,
    count: usize,
    end: u32,
) -> FmStatus {
    // SAFETY: our pointer and bytes valid for the call (ABI contract).
    let ctx = unsafe { context(host) };
    ctx.copied_answer(job, true, || {
        if count > STREAM_CHUNK_MAX || (count > 0 && bytes.is_null()) {
            return Err(format!("{count} bytes in one answer, or none given"));
        }
        // SAFETY: `count` readable bytes (ABI contract).
        let bytes = if count == 0 { &[] } else { unsafe { std::slice::from_raw_parts(bytes, count) } };
        Ok(Answer::Bytes { bytes: bytes.to_vec().into(), end: end != 0 || count == 0 })
    })
}

pub(super) unsafe extern "C" fn answer_done(host: *mut c_void, job: u64) -> FmStatus {
    // SAFETY: our pointer (ABI contract).
    status(unsafe { context(host) }.take_answer(job, Answer::Done, true))
}

pub(super) unsafe extern "C" fn answer_error(host: *mut c_void, job: u64, reason: FmStr) -> FmStatus {
    // SAFETY: our pointer and a borrowed string (ABI contract).
    let (ctx, reason) = unsafe { (context(host), reason.as_str()) };
    ctx.copied_answer(job, true, || Ok(Answer::Error(reason.map_err(|_| "text is not UTF-8")?.to_owned())))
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
            let fraction = if fraction.is_finite() && fraction >= 0.0 { fraction.min(1.0) } else { -1.0 };
            // Work the plugin started shows on its card; filemar reports the file operations itself.
            match ctx.started(job) {
                Some(super::job_start::Started::Work) => {
                    #[expect(clippy::cast_possible_truncation, reason = "a fraction from 0 to 1, or -1")]
                    let (id, fraction, text) = (job, fraction as f32, item.to_owned());
                    ctx.act(Action::ProgressUpdate { id, fraction, text });
                    return Ok(());
                }
                Some(super::job_start::Started::Operation) => return Err(FmStatus::INVALID_ARGUMENT),
                None => {}
            }
            if !lock(&ctx.jobs).contains_key(&job) {
                return Err(FmStatus::NOT_FOUND);
            }
            let progress = JobProgress { fraction, done, total, item: item.to_owned() };
            ctx.send(FromHost::JobProgress { plugin: ctx.plugin, job, progress });
            Ok(())
        })()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{NodeList, NodeParts};

    #[test]
    fn each_topic_takes_its_answers_only() {
        let nodes = |count: usize| {
            let mut list = NodeList::default();
            for _ in 0..count {
                list.push(NodeParts { id: "x", ..NodeParts::default() }, []);
            }
            Answer::Nodes(Box::new(list))
        };
        let description = Answer::Description(Box::default());
        let address = Answer::Address(Address::root("r"));
        let bytes = Answer::Bytes { bytes: vec![1].into(), end: true };
        let error = Answer::Error("gone".into());
        let message = Answer::Message { text: "Not connected".into(), command: String::new() };
        assert_eq!(JobTopic::Children.takes(&nodes(2), false), Some(false));
        assert_eq!(JobTopic::Children.takes(&nodes(0), true), Some(true));
        assert_eq!(JobTopic::Children.takes(&message, false), Some(true));
        assert_eq!(JobTopic::Children.takes(&description, true), None);
        assert_eq!(JobTopic::Describe.takes(&description, false), Some(true));
        assert_eq!(JobTopic::Describe.takes(&nodes(1), true), None);
        assert_eq!(JobTopic::Describe.takes(&message, true), None);
        assert_eq!(JobTopic::Resolve.takes(&address, true), Some(true));
        assert_eq!(JobTopic::Stat.takes(&nodes(1), false), Some(true));
        assert_eq!(JobTopic::Stat.takes(&nodes(2), true), None);
        assert_eq!(JobTopic::Read.takes(&bytes, true), Some(true));
        assert_eq!(JobTopic::Read.takes(&Answer::Done, true), None);
        assert_eq!(JobTopic::Write.takes(&Answer::Done, true), Some(true));
        assert_eq!(JobTopic::Write.takes(&bytes, true), None);
        assert_eq!(JobTopic::Operation.takes(&Answer::Done, false), Some(true));
        assert_eq!(JobTopic::Operation.takes(&address, true), None);
        assert_eq!(JobTopic::Named.takes(&address, true), Some(true));
        assert_eq!(JobTopic::Named.takes(&Answer::Done, true), None);
        assert_eq!(JobTopic::Search.takes(&nodes(3), false), Some(false));
        assert_eq!(JobTopic::Search.takes(&nodes(0), true), Some(true));
        assert_eq!(JobTopic::Search.takes(&message, true), None);
        let image = Answer::Image { width: 1, height: 1, rgba: vec![0; 4].into() };
        let document = Answer::Document { lines: Vec::new(), wrap: false, caption: String::new() };
        let text = Answer::Text(crate::protocol::Text { text: "t".into(), editable: true, caption: String::new() });
        let rows = Answer::Rows(Vec::new());
        for topic in [JobTopic::Icon, JobTopic::Thumbnail, JobTopic::Preview] {
            assert_eq!(topic.takes(&image, false), Some(true));
            assert_eq!(topic.takes(&text, true), None);
        }
        assert_eq!(JobTopic::Icon.takes(&document, true), None);
        assert_eq!(JobTopic::Preview.takes(&document, true), Some(true));
        assert_eq!(JobTopic::Viewer.takes(&document, true), Some(true));
        assert_eq!(JobTopic::Viewer.takes(&text, true), Some(true));
        assert_eq!(JobTopic::Viewer.takes(&image, true), None);
        assert_eq!(JobTopic::Properties.takes(&rows, true), Some(true));
        assert_eq!(JobTopic::Properties.takes(&text, true), None);
        assert_eq!(JobTopic::Save.takes(&Answer::Done, true), Some(true));
        assert_eq!(JobTopic::Save.takes(&text, true), None);
        for topic in [JobTopic::Children, JobTopic::Describe, JobTopic::Resolve, JobTopic::Stat, JobTopic::Read] {
            assert_eq!(topic.takes(&error, false), Some(true));
        }
    }
}

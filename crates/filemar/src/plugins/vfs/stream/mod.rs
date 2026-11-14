//! What nodes hold (API 0.9): one node as its plugin states it now ([`stat`]), reading ([`Reader`]) and writing
//! ([`Writer`]) in chunks over the IPC, and one range for a plugin's `read` ([`range`]). Every request is a job
//! of the node's plugin; what a node allows comes from its node type (`CAN_READ`, `CAN_WRITE`, `CAN_SEEK`). Everything here blocks: call it from workers, never from the UI thread.

mod reader;
#[cfg(test)]
pub(crate) mod testing;
mod writer;

pub use reader::Reader;
pub use writer::Writer;

use filemar_plugin_api::abi::{CAN_READ, CAN_SEEK, CAN_WRITE, STREAM_CHUNK_MAX};
use filemar_plugin_host::client::Value;
use filemar_plugin_host::client::{
    Address, Answer, Ask, AskWhat, CallId, JobControl, JobMsg, NodeList, ProviderClient, Reply,
};
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

/// Bytes asked for and written per request unless the caller chooses.
pub const CHUNK: usize = 1 << 20;
/// How often a waiting request looks whether its caller left.
const POLL: Duration = Duration::from_millis(50);

/// Why a request about an entry's contents failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StreamError {
    /// The entry's plugin does not run (its id), or the path names no entry.
    NotRunning(String),
    /// The node's type does not allow it (`reading`, else writing).
    Unsupported { reading: bool },
    /// The caller left.
    Stopped,
    /// The plugin (its id) answered nothing that fits.
    NoAnswer(String),
    /// The plugin's own words, or a failure of a local file.
    Failed(String),
}

impl StreamError {
    /// The message for the user; empty when the caller left.
    pub fn text(&self) -> String {
        use filemar_core::i18n::t;
        match self {
            StreamError::NotRunning(plugin) => filemar_core::tf!("The plugin “{}” is not running.", plugin),
            StreamError::Unsupported { reading: true } => t("The items of this folder cannot be read.").to_owned(),
            StreamError::Unsupported { reading: false } => t("Items cannot be written to this folder.").to_owned(),
            StreamError::Stopped => String::new(),
            StreamError::NoAnswer(plugin) => filemar_core::tf!("The plugin “{}” did not answer.", plugin),
            StreamError::Failed(text) => text.clone(),
        }
    }
}

impl std::fmt::Display for StreamError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text())
    }
}

impl std::error::Error for StreamError {}

impl From<StreamError> for std::io::Error {
    fn from(e: StreamError) -> std::io::Error {
        std::io::Error::other(e)
    }
}

/// Starts and cancels the jobs of one plugin (the plugin host; tests put a file system of their own behind it).
pub trait Jobs: Send {
    fn start(&self, ask: Ask) -> (CallId, Receiver<JobMsg>);
    fn cancel(&self, call: CallId);
}

/// The jobs of a plugin in the running host.
struct Live {
    client: ProviderClient,
    plugin: String,
}

impl Jobs for Live {
    fn start(&self, ask: Ask) -> (CallId, Receiver<JobMsg>) {
        self.client.job(&self.plugin, ask)
    }

    fn cancel(&self, call: CallId) {
        self.client.control_job(call, JobControl::Cancel);
    }
}

/// A node and the way to its plugin.
pub struct Target {
    jobs: Box<dyn Jobs>,
    /// The plugin's id.
    pub plugin: String,
    node: Address,
    /// `CAN_*` of the node's type.
    pub capabilities: u32,
}

impl Target {
    /// The node `path` with nothing allowed yet.
    fn at(path: &Path) -> Result<Target, StreamError> {
        let (plugin, ask) =
            super::jobs::about(path, AskWhat::Stat).ok_or_else(|| StreamError::NotRunning(String::new()))?;
        let client = super::super::providers::client().ok_or_else(|| StreamError::NotRunning(plugin.to_owned()))?;
        Ok(Target {
            jobs: Box::new(Live { client, plugin: plugin.to_owned() }),
            plugin: plugin.to_owned(),
            node: ask.node,
            capabilities: 0,
        })
    }

    /// The node `path` as its plugin states it now, with what its node type allows.
    fn stated(path: &Path, stop: &dyn Fn() -> bool) -> Result<(Target, Stat), StreamError> {
        let mut target = Target::at(path)?;
        let flying = target.start(AskWhat::Stat);
        let stat = match target.wait(&flying, stop)? {
            Answer::Nodes(nodes) if nodes.len() == 1 => Stat { nodes },
            _ => return Err(StreamError::NoAnswer(target.plugin.clone())),
        };
        target.capabilities = super::types::capabilities(&target.plugin, stat.node_type());
        Ok((target, stat))
    }

    /// The node `path`, which its plugin is asked for; `stop` ends the wait early.
    pub fn of(path: &Path, stop: &dyn Fn() -> bool) -> Result<Target, StreamError> {
        Target::stated(path, stop).map(|(target, _)| target)
    }

    /// The node `path` of the node type `node_type` (an id of its plugin's), which need not exist yet.
    pub fn of_type(path: &Path, node_type: &str) -> Result<Target, StreamError> {
        let mut target = Target::at(path)?;
        target.capabilities = super::types::capabilities(&target.plugin, node_type);
        Ok(target)
    }

    /// A node behind `jobs` (tests).
    #[cfg(test)]
    pub fn with(jobs: Box<dyn Jobs>, capabilities: u32) -> Target {
        Target { jobs, plugin: "test".to_owned(), node: Address::root("f").child("e"), capabilities }
    }

    pub fn can_read(&self) -> bool {
        self.capabilities & CAN_READ != 0
    }

    pub fn can_write(&self) -> bool {
        self.capabilities & CAN_WRITE != 0
    }

    pub fn can_seek(&self) -> bool {
        self.capabilities & CAN_SEEK != 0
    }

    /// Sends the request `what` about the node.
    fn start(&self, what: AskWhat) -> Flying {
        let (call, answers) = self.jobs.start(Ask { node: self.node.clone(), what });
        Flying { call, answers }
    }

    /// Asks for up to `length` bytes from `offset`.
    fn read(&self, offset: u64, length: usize) -> Flying {
        self.start(AskWhat::Read { offset, length: length.min(STREAM_CHUNK_MAX) as u64 })
    }

    /// Waits for the one answer of `flying` as long as the plugin needs: until it answers, it stops, or `stop`
    /// is true (the plugin hears that the job is cancelled).
    fn wait(&self, flying: &Flying, stop: &dyn Fn() -> bool) -> Result<Answer, StreamError> {
        // A long wait shows in the status bar, where the user can give it up.
        let waiting = super::super::waits::Wait::new(&self.plugin);
        loop {
            if stop() || waiting.given_up() {
                self.jobs.cancel(flying.call);
                return Err(StreamError::Stopped);
            }
            match flying.answers.recv_timeout(POLL) {
                Ok(JobMsg::Progress(progress)) => waiting.progress(&progress),
                Ok(JobMsg::Answer { answer: Some(Answer::Error(text)), .. }) => return Err(StreamError::Failed(text)),
                Ok(JobMsg::Answer { answer: Some(answer), .. }) => return Ok(answer),
                Ok(JobMsg::Answer { answer: None, .. }) => return Err(StreamError::NoAnswer(self.plugin.clone())),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(StreamError::NotRunning(self.plugin.clone())),
            }
        }
    }

    /// The bytes of a read's answer (at most the `asked` ones) and whether the node ends with them.
    fn bytes(&self, answer: Answer, asked: u64) -> Result<(Vec<u8>, bool), StreamError> {
        match answer {
            Answer::Bytes { bytes, end } if bytes.0.len() as u64 <= asked => {
                let end = end || bytes.0.is_empty();
                Ok((bytes.0, end))
            }
            _ => Err(StreamError::NoAnswer(self.plugin.clone())),
        }
    }
}

/// A request whose answer is still to come.
struct Flying {
    call: CallId,
    answers: Receiver<JobMsg>,
}

/// One node as its plugin states it now.
#[derive(Clone, Debug)]
pub struct Stat {
    /// The one node.
    pub nodes: Box<NodeList>,
}

impl Stat {
    /// The id of the node's type.
    pub fn node_type(&self) -> &str {
        self.nodes.node_type(0)
    }

    pub fn is_container(&self) -> bool {
        self.nodes.is_container(0)
    }

    /// The node's shown name.
    pub fn label(&self) -> &str {
        self.nodes.label(0)
    }

    /// The node's value for field `field` of its container's profile.
    pub fn value(&self, field: usize) -> Value<'_> {
        self.nodes.value(0, field)
    }

    /// A number that changes when one of the node's values does; `None` for a node without values, whose state
    /// nothing tells.
    pub fn version(&self) -> Option<u64> {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        let mut any = false;
        for value in self.nodes.values_of(0) {
            match value {
                Value::None => 0u8.hash(&mut hasher),
                Value::Text(text) => (1u8, text).hash(&mut hasher),
                Value::Number(number) => (2u8, number).hash(&mut hasher),
            }
            any |= value != Value::None;
        }
        any.then(|| hasher.finish())
    }
}

/// The node `path` as its plugin states it now, without reading the children of its container.
pub fn stat(path: &Path, stop: &dyn Fn() -> bool) -> Result<Stat, StreamError> {
    let (target, stat) = Target::stated(path, stop)?;
    if !target.can_read() && !target.can_write() {
        return Err(StreamError::Unsupported { reading: true });
    }
    Ok(stat)
}

/// The node `path` as its plugin states it now and what its type allows (`CAN_*`) – also a node that holds
/// nothing filemar may read or write.
pub fn node(path: &Path, stop: &dyn Fn() -> bool) -> Result<(Stat, u32), StreamError> {
    let (target, stat) = Target::stated(path, stop)?;
    Ok((stat, target.capabilities))
}

/// [`range`] as the reply to a plugin's `read`: the bytes, or why there are none.
pub fn reply(path: &Path, offset: u64, length: u64, stop: &dyn Fn() -> bool) -> Reply {
    match range(path, offset, length, stop) {
        Ok((bytes, end)) => Reply::Bytes { bytes: bytes.into(), end },
        Err(StreamError::NotRunning(_)) => Reply::NOT_FOUND,
        Err(StreamError::Unsupported { .. }) => Reply::UNSUPPORTED,
        Err(e) => Reply::Failed(e.text()),
    }
}

/// Up to `length` bytes from `offset` of what the node `path` holds and whether it ends with them, for another
/// plugin's `read`: asked from the node's plugin where its type can seek, else read from filemar's copy of it,
/// which is read from the node's start as far as the range needs. `stop`: the asking plugin no longer waits.
pub fn range(path: &Path, offset: u64, length: u64, stop: &dyn Fn() -> bool) -> Result<(Vec<u8>, bool), StreamError> {
    let target = Target::of(path, stop)?;
    if !target.can_read() {
        return Err(StreamError::Unsupported { reading: true });
    }
    let length = length.min(STREAM_CHUNK_MAX as u64);
    if target.can_seek() {
        let flying = target.read(offset, length as usize);
        let answer = target.wait(&flying, stop)?;
        return target.bytes(answer, length);
    }
    super::cache::range(path, offset, length, stop)
}

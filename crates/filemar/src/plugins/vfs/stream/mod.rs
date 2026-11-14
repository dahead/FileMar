//! The contents of entries of virtual file systems (API 0.9): one entry's metadata ([`stat`]), reading
//! ([`Reader`]) and writing ([`Writer`]) in chunks over the IPC, and one range for a plugin's `read` ([`range`]).
//! Every request is a job of the entry's plugin; what an entry allows comes from the profile of its level
//! (`CAN_READ`, `CAN_WRITE`, `CAN_SEEK`). Everything here blocks: call it from workers, never from the UI thread.

mod reader;
#[cfg(test)]
mod testing;
mod writer;

pub use reader::Reader;
pub use writer::Writer;

use filemar_core::{chain, virtual_folder};
use filemar_plugin_api::abi::{
    CAN_READ, CAN_SEEK, CAN_WRITE, ENTRY_HAS_MODIFIED, ENTRY_HAS_SIZE, PROVIDE_READ, PROVIDE_STAT, PROVIDER_FOLDER,
    STREAM_CHUNK_MAX,
};
use filemar_plugin_host::client::{
    CallId, EntryList, JobControl, JobMsg, ProvideRequest, Provided, ProviderClient, Reply,
};
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

/// Bytes asked for and written per request unless the caller chooses.
pub const CHUNK: usize = 1 << 20;
/// How often a waiting request looks whether its caller left.
const POLL: Duration = Duration::from_millis(50);
/// How long a plugin may stay silent on a request made for another plugin's `read`, where no user can cancel.
const STALL: Duration = Duration::from_secs(120);

/// Why a request about an entry's contents failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StreamError {
    /// The entry's plugin does not run (its id), or the path names no entry.
    NotRunning(String),
    /// The entry's level does not allow it (`reading`, else writing).
    Unsupported { reading: bool },
    /// The caller left.
    Stopped,
    /// The plugin (its id) answered nothing that fits, or nothing in time.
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
    fn start(&self, request: ProvideRequest) -> (CallId, Receiver<JobMsg>);
    fn cancel(&self, call: CallId);
}

/// The jobs of a plugin in the running host.
struct Live {
    client: ProviderClient,
    plugin: String,
}

impl Jobs for Live {
    fn start(&self, request: ProvideRequest) -> (CallId, Receiver<JobMsg>) {
        self.client.job(&self.plugin, request)
    }

    fn cancel(&self, call: CallId) {
        self.client.control_job(call, JobControl::Cancel);
    }
}

/// An entry and the way to its plugin.
pub struct Target {
    jobs: Box<dyn Jobs>,
    /// The plugin's id.
    pub plugin: String,
    folder: String,
    path: String,
    segments: Vec<String>,
    /// `CAN_*` of the entry's level.
    pub capabilities: u32,
}

impl Target {
    /// The entry `path` (its address) with the capabilities of the level it lies in.
    pub fn of(path: &Path) -> Result<Target, StreamError> {
        let none = || StreamError::NotRunning(String::new());
        let (level, text) = virtual_folder::vfs_level(path).zip(path.to_str()).ok_or_else(none)?;
        let not_running = || StreamError::NotRunning(level.plugin.to_owned());
        let above = chain::parent(text, level.argument).ok_or_else(not_running)?;
        let client = super::super::providers::client().ok_or_else(not_running)?;
        // What the level offers is in its profile, which its description names: asked now when no list visited
        // the level in this run.
        let named = match super::levels::get(above) {
            Some(described) => described.profile,
            None => match super::address::describe(Path::new(above), &|| false) {
                Ok(level) => {
                    let level = level.unwrap_or_default();
                    let described = super::levels::Described {
                        title: level.title,
                        address: level.address,
                        status: level.status,
                        profile: level.profile,
                    };
                    super::levels::set(above, described.clone());
                    described.profile
                }
                Err(text) if text.is_empty() => return Err(not_running()),
                Err(text) => return Err(StreamError::Failed(text)),
            },
        };
        let profile = super::profiles::of_level_named(Path::new(above), &named).ok_or_else(not_running)?;
        Ok(Target {
            jobs: Box::new(Live { client, plugin: level.plugin.to_owned() }),
            plugin: level.plugin.to_owned(),
            folder: level.folder.to_owned(),
            path: text.to_owned(),
            segments: chain::segment_list(level.argument),
            capabilities: profile.capabilities,
        })
    }

    /// An entry behind `jobs` (tests).
    #[cfg(test)]
    pub fn with(jobs: Box<dyn Jobs>, capabilities: u32) -> Target {
        let (plugin, folder, path) = ("test".to_owned(), "f".to_owned(), chain::path("test", "f", &["e"]));
        Target { jobs, plugin, folder, path, segments: vec!["e".to_owned()], capabilities }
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

    /// A request about the entry.
    fn request(&self, reason: u32) -> ProvideRequest {
        ProvideRequest {
            provider: self.folder.clone(),
            kind: PROVIDER_FOLDER,
            path: self.path.clone(),
            segments: self.segments.clone(),
            reason,
            ..ProvideRequest::default()
        }
    }

    fn start(&self, request: ProvideRequest) -> Flying {
        let (call, answers) = self.jobs.start(request);
        Flying { call, answers }
    }

    /// Asks for up to `length` bytes from `offset`.
    fn read(&self, offset: u64, length: usize) -> Flying {
        let length = length.min(STREAM_CHUNK_MAX) as u64;
        self.start(ProvideRequest { offset, length, ..self.request(PROVIDE_READ) })
    }

    /// Waits for the one answer of `flying`. `stall`: the longest silence of the plugin that is waited out.
    fn wait(&self, flying: &Flying, stop: &dyn Fn() -> bool, stall: Option<Duration>) -> Result<Provided, StreamError> {
        let mut heard = Instant::now();
        loop {
            if stop() {
                self.jobs.cancel(flying.call);
                return Err(StreamError::Stopped);
            }
            match flying.answers.recv_timeout(POLL) {
                Ok(JobMsg::Answer(Some(Provided::Pending)) | JobMsg::Progress(_)) => heard = Instant::now(),
                Ok(
                    JobMsg::Answer(Some(Provided::Error(text)))
                    | JobMsg::Later { data: Some(Provided::Error(text)), .. },
                ) => {
                    return Err(StreamError::Failed(text));
                }
                Ok(JobMsg::Answer(Some(data)) | JobMsg::Later { data: Some(data), .. }) => return Ok(data),
                Ok(JobMsg::Answer(None) | JobMsg::Later { data: None, .. }) => {
                    return Err(StreamError::NoAnswer(self.plugin.clone()));
                }
                Err(RecvTimeoutError::Timeout) if stall.is_some_and(|limit| heard.elapsed() > limit) => {
                    self.jobs.cancel(flying.call);
                    return Err(StreamError::NoAnswer(self.plugin.clone()));
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(StreamError::NotRunning(self.plugin.clone())),
            }
        }
    }

    /// The bytes of a read's answer (at most the `asked` ones) and whether the entry ends with them.
    fn bytes(&self, answer: Provided, asked: u64) -> Result<(Vec<u8>, bool), StreamError> {
        match answer {
            Provided::Bytes { bytes, end } if bytes.0.len() as u64 <= asked => {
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

/// What a plugin says about one entry.
#[derive(Clone, Debug)]
pub struct Stat {
    /// The one entry.
    pub entries: Box<EntryList>,
}

impl Stat {
    /// `ENTRY_FILE` … `ENTRY_OTHER`.
    pub fn kind(&self) -> u8 {
        self.entries.entries[0].kind
    }

    /// The size in bytes, if the plugin knows it.
    pub fn size(&self) -> Option<u64> {
        (u32::from(self.entries.flags(0)) & ENTRY_HAS_SIZE != 0).then(|| self.entries.meta(0).0)
    }

    /// Seconds since the Unix epoch of the last change, if the plugin knows it.
    pub fn modified(&self) -> Option<i64> {
        (u32::from(self.entries.flags(0)) & ENTRY_HAS_MODIFIED != 0).then(|| self.entries.meta(0).1)
    }
}

/// The metadata of the entry `path`, asked from its plugin without listing its level.
pub fn stat(path: &Path, stop: &dyn Fn() -> bool) -> Result<Stat, StreamError> {
    let target = Target::of(path)?;
    if !target.can_read() && !target.can_write() {
        return Err(StreamError::Unsupported { reading: true });
    }
    stat_of(&target, stop)
}

fn stat_of(target: &Target, stop: &dyn Fn() -> bool) -> Result<Stat, StreamError> {
    let flying = target.start(target.request(PROVIDE_STAT));
    match target.wait(&flying, stop, None)? {
        Provided::Entries(entries) if entries.len() == 1 => Ok(Stat { entries }),
        _ => Err(StreamError::NoAnswer(target.plugin.clone())),
    }
}

/// [`range`] as the reply to a plugin's `read`: the bytes, or why there are none.
pub fn reply(path: &Path, offset: u64, length: u64) -> Reply {
    match range(path, offset, length) {
        Ok((bytes, end)) => Reply::Bytes { bytes: bytes.into(), end },
        Err(StreamError::NotRunning(_)) => Reply::NOT_FOUND,
        Err(StreamError::Unsupported { .. }) => Reply::UNSUPPORTED,
        Err(e) => Reply::Failed(e.text()),
    }
}

/// Up to `length` bytes from `offset` of the entry `path` and whether it ends with them, for another plugin's
/// `read`: asked from the entry's plugin where its level can seek, else read from the copy of the whole entry in
/// filemar's cache (fetched first).
pub fn range(path: &Path, offset: u64, length: u64) -> Result<(Vec<u8>, bool), StreamError> {
    let target = Target::of(path)?;
    if !target.can_read() {
        return Err(StreamError::Unsupported { reading: true });
    }
    let length = length.min(STREAM_CHUNK_MAX as u64);
    if target.can_seek() {
        let flying = target.read(offset, length as usize);
        let answer = target.wait(&flying, &|| false, Some(STALL))?;
        return target.bytes(answer, length);
    }
    let fetched = super::cache::fetch(path, &|| false, Some(STALL))?;
    fetched.read(offset, length).map_err(|e| StreamError::Failed(e.to_string()))
}

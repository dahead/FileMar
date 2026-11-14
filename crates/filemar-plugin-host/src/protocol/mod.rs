//! The internal IPC between filemar and its plugin host: length-prefixed postcard messages over a local socket.
//!
//! Not a public API: filemar and the host ship together, and the [`FromHost::Hello`] handshake refuses a host of
//! another build. Change [`PROTOCOL_REVISION`] with every change of the messages below or of [`data`].

mod data;

pub use data::*;

use filemar_platform::local_socket::Stream;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::Arc;

/// Bumped on every change of the messages.
pub const PROTOCOL_REVISION: u32 = 26;

/// Identifies a build of filemar / the host: both must report the same.
pub fn build_id() -> String {
    format!("{}+ipc{PROTOCOL_REVISION}", env!("CARGO_PKG_VERSION"))
}

/// Largest message accepted: the largest image a provider may hand over (4096 × 4096 RGBA, 64 MB) with room to
/// spare. A larger message is refused by the writer, which goes on with the next one.
pub const MAX_FRAME: u32 = 96 << 20;

/// filemar's number for a loaded plugin, valid for one run of the host.
pub type PluginKey = u32;

/// Number of one call from filemar to a plugin, answered by [`FromHost::Done`], [`FromHost::Provided`] or
/// [`FromHost::Asked`]; for a [`ToHost::Ask`] and a [`ToHost::AskFile`] also the number of its job.
pub type CallId = u64;

/// Number of one query of a plugin, answered by [`ToHost::Reply`]; unique in one run of the host.
pub type QueryId = u64;

/// filemar → host.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum ToHost {
    /// filemar's answer to [`FromHost::Hello`], the first message the host reads: the connection stands. A host
    /// that reads anything else first ends.
    Welcome,
    /// The heartbeat, sent while calls are open: answered by [`FromHost::Pong`] with the same `seq`.
    Ping { seq: u64 },
    /// Loads a plugin library; answered by [`FromHost::Loaded`].
    Load(LoadSpec),
    /// Runs a command of a loaded plugin; answered by [`FromHost::Done`].
    Invoke { call: CallId, plugin: PluginKey, invocation: Invocation },
    /// Hands a plugin an event it subscribed to; answered by [`FromHost::Done`].
    Event { call: CallId, plugin: PluginKey, event: Event },
    /// Asks a plugin's provider for data; answered by [`FromHost::Provided`].
    Provide { call: CallId, plugin: PluginKey, request: ProvideRequest },
    /// Asks a plugin about a node (API 0.9); answered by [`FromHost::Asked`] once the plugin's function returned,
    /// and by [`FromHost::JobAnswer`]s – before or after it – with what the plugin answers.
    Ask { call: CallId, plugin: PluginKey, ask: Ask },
    /// Asks a plugin about a file (API 0.9); answered as [`ToHost::Ask`].
    AskFile { call: CallId, plugin: PluginKey, ask: FileAsk },
    /// filemar's answer to [`FromHost::Query`].
    Reply { query: QueryId, reply: Reply },
    /// Shuts a plugin down and unloads its library; answered by [`FromHost::Unloaded`].
    Unload { plugin: PluginKey },
    /// Shut every plugin down and exit (closing the socket alone does not reach the host's reading thread).
    Exit,
}

/// What the host needs to load one plugin.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct LoadSpec {
    pub plugin: PluginKey,
    /// The manifest's id, for messages.
    pub id: String,
    pub library: PathBuf,
    /// The plugin's storage folder; the host creates it.
    pub storage_dir: PathBuf,
    /// filemar's UI language code.
    pub language: String,
    /// filemar's version.
    pub app_version: String,
    pub theme: Theme,
    /// The values of the plugin's settings the user changed: (id, value).
    pub settings: Vec<(String, String)>,
    /// The API minor of the plugin's manifest: the plugin is treated as built for the smaller of it and its
    /// library's (a plugin built with a newer SDK that declares an older API keeps the older behavior).
    pub api_minor: u16,
}

/// What a command runs on; see `filemar_plugin_api::abi::FmInvocation`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Invocation {
    /// The plugin's own command id (without filemar's prefix).
    pub command: String,
    pub folder: String,
    pub selection: Vec<String>,
    pub focused: Option<String>,
}

/// host → filemar.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum FromHost {
    /// First message after connecting; filemar answers [`ToHost::Welcome`] or ends the host.
    Hello {
        build: String,
        token: u64,
    },
    /// Answer to [`ToHost::Ping`]: the host is alive. `silent`: the plugins that run a call and gave no sign of
    /// life since the last ping, with the number of pings in a row they left unanswered.
    Pong {
        seq: u64,
        silent: Vec<(PluginKey, u32)>,
    },
    /// The plugin no longer waits for filemar's reply to its query (the job it asked for was cancelled).
    QueryDropped {
        query: QueryId,
    },
    /// Answer to [`ToHost::Load`]; contributions made while loading arrive before it.
    Loaded {
        plugin: PluginKey,
        result: Result<(), String>,
    },
    /// Answer to [`ToHost::Unload`]: the plugin is gone, with all its contributions.
    Unloaded {
        plugin: PluginKey,
    },
    /// The plugin added something (while loading or at any time later).
    Contribute {
        plugin: PluginKey,
        contribution: Contribution,
    },
    /// The plugin removed contributions by id (a command takes its menu items along: all ids are listed).
    Withdraw {
        plugin: PluginKey,
        ids: Vec<String>,
    },
    Log {
        plugin: PluginKey,
        level: LogLevel,
        text: String,
    },
    /// A message for the status bar.
    Status {
        plugin: PluginKey,
        error: bool,
        text: String,
    },
    /// The events the plugin wants (`EVENT_*` flags).
    Subscribe {
        plugin: PluginKey,
        events: u32,
    },
    /// The plugin's data of one folder, replacing the previous data of that folder.
    FolderData {
        plugin: PluginKey,
        data: FolderData,
    },
    /// One part of the plugin's data of one folder (API 0.9), replacing that part.
    FolderPart {
        plugin: PluginKey,
        folder: String,
        part: FolderPart,
    },
    /// The plugin removed its data of a folder (empty: of every folder).
    ClearFolder {
        plugin: PluginKey,
        folder: String,
    },
    /// The entries of one of the plugin's navigation pane sections, replacing the previous ones.
    SidebarEntries {
        plugin: PluginKey,
        section: String,
        entries: Vec<SidebarEntry>,
    },
    /// Answer to [`ToHost::Invoke`] and [`ToHost::Event`]; an error was logged by the plugin.
    Done {
        call: CallId,
        ok: bool,
    },
    /// Answer to [`ToHost::Provide`]; `None`: nothing (the plugin handed over nothing or failed).
    Provided {
        call: CallId,
        data: Option<Provided>,
    },
    /// The plugin asks filemar something; [`ToHost::Reply`] answers.
    Query {
        query: QueryId,
        plugin: PluginKey,
        request: Query,
    },
    /// The plugin asks filemar to do something.
    Act {
        plugin: PluginKey,
        action: Action,
    },
    /// Answer to [`ToHost::Ask`] and [`ToHost::AskFile`]: the plugin's function returned. `taken` false: the plugin does not answer the
    /// request (it is not running, has no such function, refused or failed) and no [`FromHost::JobAnswer`]
    /// follows.
    Asked {
        call: CallId,
        taken: bool,
    },
    /// An answer of the plugin to the job `job` (API 0.9), of a kind its request takes; `done`: the last one.
    JobAnswer {
        plugin: PluginKey,
        job: CallId,
        answer: Answer,
        done: bool,
    },
    /// How far the open job `job` is (API 0.9); paced by the host.
    JobProgress {
        plugin: PluginKey,
        job: CallId,
        progress: JobProgress,
    },
    /// What the container `path` says about itself changed (API 0.9).
    DescriptionChanged {
        plugin: PluginKey,
        path: String,
        description: Description,
    },
    /// Children of the container `path` changed (API 0.9).
    NodesChanged {
        plugin: PluginKey,
        path: String,
        added: NodeList,
        changed: NodeList,
        removed: Vec<String>,
    },
}

impl FromHost {
    /// The plugin a message is about; `None` for the handshake and the answers to calls.
    pub fn plugin(&self) -> Option<PluginKey> {
        match self {
            FromHost::Hello { .. }
            | FromHost::Pong { .. }
            | FromHost::QueryDropped { .. }
            | FromHost::Done { .. }
            | FromHost::Provided { .. }
            | FromHost::Asked { .. } => None,
            FromHost::Loaded { plugin, .. }
            | FromHost::Unloaded { plugin }
            | FromHost::Contribute { plugin, .. }
            | FromHost::Withdraw { plugin, .. }
            | FromHost::Log { plugin, .. }
            | FromHost::Status { plugin, .. }
            | FromHost::Subscribe { plugin, .. }
            | FromHost::FolderData { plugin, .. }
            | FromHost::FolderPart { plugin, .. }
            | FromHost::ClearFolder { plugin, .. }
            | FromHost::SidebarEntries { plugin, .. }
            | FromHost::Query { plugin, .. }
            | FromHost::Act { plugin, .. }
            | FromHost::JobAnswer { plugin, .. }
            | FromHost::JobProgress { plugin, .. }
            | FromHost::DescriptionChanged { plugin, .. }
            | FromHost::NodesChanged { plugin, .. } => Some(*plugin),
        }
    }

    /// The message holds a password or another value of a form: its frame is overwritten once it is read.
    pub fn carries_secrets(&self) -> bool {
        matches!(self, FromHost::Act { action: Action::Dialog { dialog, .. }, .. } if !dialog.fields.is_empty())
    }
}

impl ToHost {
    /// The message holds a form's values: its frame is overwritten once it is written or read.
    pub fn carries_secrets(&self) -> bool {
        matches!(self, ToHost::Event { event: Event::Dialog { .. } | Event::DialogChanged { .. }, .. })
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum LogLevel {
    Error,
    Warn,
    Info,
    Debug,
}

/// Writes one message: 4-byte little-endian length, then the postcard bytes. A message larger than [`MAX_FRAME`]
/// is not written (`InvalidInput`), so the connection stays usable.
pub fn write_frame<T: Serialize>(out: &mut impl Write, message: &T, buf: &mut Vec<u8>) -> io::Result<()> {
    write_frame_within(out, message, buf, MAX_FRAME)
}

/// [`write_frame`] with another limit than [`MAX_FRAME`] (tests).
pub(crate) fn write_frame_within<T: Serialize>(
    out: &mut impl Write,
    message: &T,
    buf: &mut Vec<u8>,
    limit: u32,
) -> io::Result<()> {
    buf.clear();
    buf.extend_from_slice(&[0; 4]);
    let mut bytes = postcard::to_extend(message, std::mem::take(buf)).map_err(io::Error::other)?;
    let size = bytes.len() - 4;
    let result = match u32::try_from(size).ok().filter(|&l| l <= limit) {
        Some(len) => {
            bytes[..4].copy_from_slice(&len.to_le_bytes());
            out.write_all(&bytes).and_then(|()| out.flush())
        }
        None => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("a message of {} MB is larger than the limit of {} MB", size >> 20, limit >> 20),
        )),
    };
    *buf = bytes;
    release_large(buf);
    result
}

/// A frame buffer keeps at most this much capacity between messages.
const KEEP_BUFFER: usize = 256 * 1024;

/// Gives a buffer that grew for a large message (a folder's data, a selection of 100k paths) back, instead of
/// holding megabytes for the rest of the session.
fn release_large(buf: &mut Vec<u8>) {
    if buf.capacity() > KEEP_BUFFER {
        *buf = Vec::new();
    }
}

/// Reads one message written by [`write_frame`]; `UnexpectedEof` when the other side closed the connection.
pub fn read_frame<T: DeserializeOwned>(input: &mut impl Read, buf: &mut Vec<u8>) -> io::Result<T> {
    let mut len = [0; 4];
    input.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len);
    if len > MAX_FRAME {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "message too large"));
    }
    buf.clear();
    buf.resize(len as usize, 0);
    input.read_exact(buf)?;
    let message = postcard::from_bytes(buf).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e));
    release_large(buf);
    message
}

/// A local socket shared by a reading and a writing thread (`&Stream` reads and writes; splitting is deprecated).
#[derive(Clone)]
pub struct SharedStream(Arc<Stream>);

impl SharedStream {
    pub fn new(stream: Stream) -> SharedStream {
        SharedStream(Arc::new(stream))
    }
}

impl Read for SharedStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        (&*self.0).read(buf)
    }
}

impl Write for SharedStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        (&*self.0).write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        (&*self.0).flush()
    }
}

/// What filemar writes to the host's standard input: `<socket name> <token as hex>` and a line end. Not the
/// command line, which other users can read.
pub fn host_greeting(socket: &str, token: u64) -> String {
    format!("{socket} {token:x}\n")
}

/// Parses [`host_greeting`].
pub fn parse_host_greeting(line: &str) -> Option<(String, u64)> {
    let (socket, token) = line.trim_end().split_once(' ')?;
    (!socket.is_empty()).then_some(())?;
    Some((socket.to_owned(), u64::from_str_radix(token, 16).ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_round_trip() {
        let messages = vec![
            FromHost::Hello { build: build_id(), token: 7 },
            FromHost::Contribute {
                plugin: 3,
                contribution: Contribution::MenuItem {
                    id: "m".into(),
                    command: "c".into(),
                    targets: 5,
                    extensions: vec!["md".into()],
                    drive_kinds: 0,
                    node_types: Vec::new(),
                    parent: String::new(),
                },
            },
            FromHost::Done { call: 9, ok: false },
        ];
        let (mut wire, mut buf) = (Vec::new(), Vec::new());
        for m in &messages {
            write_frame(&mut wire, m, &mut buf).unwrap();
        }
        let mut input = wire.as_slice();
        let read: Vec<FromHost> = (0..3).map(|_| read_frame(&mut input, &mut buf).unwrap()).collect();
        assert_eq!(read, messages);
    }

    #[test]
    fn a_large_frame_does_not_keep_its_buffer() {
        let big = FromHost::Log { plugin: 1, level: LogLevel::Info, text: "x".repeat(2 * KEEP_BUFFER) };
        let (mut wire, mut buf) = (Vec::new(), Vec::new());
        write_frame(&mut wire, &big, &mut buf).unwrap();
        assert!(buf.capacity() <= KEEP_BUFFER);
        let read: FromHost = read_frame(&mut wire.as_slice(), &mut buf).unwrap();
        assert_eq!(read, big);
        assert!(buf.capacity() <= KEEP_BUFFER);
    }

    #[test]
    fn the_largest_image_fits_in_a_frame() {
        use filemar_plugin_api::abi::IMAGE_MAX_SIZE;
        let pixels = u64::from(IMAGE_MAX_SIZE) * u64::from(IMAGE_MAX_SIZE) * 4;
        // The pixels, the length prefix of the bytes and the message around them.
        assert!(pixels + 4096 <= u64::from(MAX_FRAME), "{pixels} bytes of pixels, frames up to {MAX_FRAME}");
    }

    #[test]
    fn an_oversized_frame_is_not_written() {
        let big = FromHost::Log { plugin: 1, level: LogLevel::Info, text: "x".repeat(2000) };
        let (mut wire, mut buf) = (Vec::new(), Vec::new());
        let err = write_frame_within(&mut wire, &big, &mut buf, 1000).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        assert!(wire.is_empty());
        write_frame_within(&mut wire, &FromHost::Done { call: 1, ok: true }, &mut buf, 1000).unwrap();
        assert_eq!(
            read_frame::<FromHost>(&mut wire.as_slice(), &mut buf).unwrap(),
            FromHost::Done { call: 1, ok: true }
        );
    }

    #[test]
    fn read_reports_eof_at_the_end() {
        let err = read_frame::<ToHost>(&mut [].as_slice(), &mut Vec::new()).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn host_greeting_round_trip() {
        let line = host_greeting("filemar-plugins-1-ab", 0xdead_beef);
        assert_eq!(parse_host_greeting(&line), Some(("filemar-plugins-1-ab".into(), 0xdead_beef)));
        assert_eq!(parse_host_greeting("--connect x --token 1"), None);
        assert_eq!(parse_host_greeting(""), None);
    }

    #[test]
    fn form_values_are_secrets_that_never_show_in_debug_output() {
        let values = vec![("password".to_owned(), "hunter2".into())];
        let event = Event::Dialog { id: 1, button: 0, text: String::new(), choice: -1, values };
        let answer = ToHost::Event { call: 1, plugin: 1, event };
        assert!(answer.carries_secrets());
        assert!(!format!("{answer:?}").contains("hunter2"));
        let changed = Event::DialogChanged { id: 1, field: "password".into(), value: "hunter2".into() };
        assert!(ToHost::Event { call: 2, plugin: 1, event: changed }.carries_secrets());
        assert!(!ToHost::Event { call: 3, plugin: 1, event: Event::App(1) }.carries_secrets());
        let field = FormField { value: "hunter2".into(), ..FormField::default() };
        let dialog = Dialog { fields: vec![field], ..Dialog::default() };
        let form = FromHost::Act { plugin: 1, action: Action::Dialog { id: 1, dialog } };
        assert!(form.carries_secrets());
        assert!(!format!("{form:?}").contains("hunter2"));
    }
}

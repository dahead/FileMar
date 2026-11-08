//! The internal IPC between filemar and its plugin host: length-prefixed postcard messages over a local socket.
//!
//! Not a public API: filemar and the host ship together, and the [`FromHost::Hello`] handshake refuses a host of
//! another build. Change [`PROTOCOL_REVISION`] with every change of the messages below.

use interprocess::local_socket::Stream;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::Arc;

/// Bumped on every change of the messages.
pub const PROTOCOL_REVISION: u32 = 2;

/// Identifies a build of filemar / the host: both must report the same.
pub fn build_id() -> String {
    format!("{}+ipc{PROTOCOL_REVISION}", env!("CARGO_PKG_VERSION"))
}

/// Largest message accepted (a folder's names can be a few MB).
const MAX_FRAME: u32 = 64 << 20;

/// filemar's number for a loaded plugin, valid for one run of the host.
pub type PluginKey = u32;

/// Number of one call from filemar to a plugin, answered by [`FromHost::Done`].
pub type CallId = u64;

/// filemar → host.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum ToHost {
    /// Loads a plugin library; answered by [`FromHost::Loaded`].
    Load(LoadSpec),
    /// Runs a command of a loaded plugin; answered by [`FromHost::Done`].
    Invoke { call: CallId, plugin: PluginKey, invocation: Invocation },
    /// Hands a plugin an event it subscribed to; answered by [`FromHost::Done`].
    Event { call: CallId, plugin: PluginKey, event: Event },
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

/// An event for a plugin; see `filemar_plugin_api::abi::FmEvent`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Event {
    /// `reason`: `FOLDER_*`.
    Folder { folder: String, reason: u32 },
}

impl Event {
    /// The `EVENT_*` flag a plugin subscribes to for this event.
    pub fn flag(&self) -> u32 {
        match self {
            Event::Folder { .. } => filemar_plugin_api::abi::EVENT_FOLDER,
        }
    }
}

/// host → filemar.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum FromHost {
    /// First message after connecting.
    Hello {
        build: String,
        token: u64,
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
    /// The plugin removed its data of a folder (empty: of every folder).
    ClearFolder {
        plugin: PluginKey,
        folder: String,
    },
    /// Answer to [`ToHost::Invoke`]; an error was logged by the plugin.
    Done {
        call: CallId,
        ok: bool,
    },
}

/// Something a plugin adds to filemar. Ids are the plugin's own (filemar adds its prefix).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Contribution {
    Command { id: String, title: String, description: String, shortcut: String },
    MenuItem { id: String, command: String, targets: u32, extensions: Vec<String>, drive_kinds: u32 },
    Column(Column),
    Mark(Mark),
    Icon(Icon),
}

impl Contribution {
    pub fn id(&self) -> &str {
        match self {
            Contribution::Command { id, .. } | Contribution::MenuItem { id, .. } => id,
            Contribution::Column(c) => &c.id,
            Contribution::Mark(m) => &m.id,
            Contribution::Icon(i) => &i.id,
        }
    }
}

/// See `filemar_plugin_api::abi::FmColumn`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Column {
    pub id: String,
    pub title: String,
    pub description: String,
    pub width: u32,
    pub align: u32,
}

/// See `filemar_plugin_api::abi::FmMark`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Mark {
    pub id: String,
    /// Column id; empty: none.
    pub column: String,
    pub text: String,
    pub label: String,
    pub color: u32,
    pub color_dark: u32,
    pub flags: u32,
}

/// See `filemar_plugin_api::abi::FmIcon`: straight RGBA.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Icon {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub drive_kinds: u32,
}

impl std::fmt::Debug for Icon {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Icon({} {}x{}, drives {:#x})", self.id, self.width, self.height, self.drive_kinds)
    }
}

/// See `filemar_plugin_api::abi::FmFolderData`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct FolderData {
    pub folder: String,
    /// (item name, mark id).
    pub marks: Vec<(String, String)>,
    pub status: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum LogLevel {
    Error,
    Warn,
    Info,
    Debug,
}

/// Writes one message: 4-byte little-endian length, then the postcard bytes.
pub fn write_frame<T: Serialize>(out: &mut impl Write, message: &T, buf: &mut Vec<u8>) -> io::Result<()> {
    buf.clear();
    buf.extend_from_slice(&[0; 4]);
    let mut bytes = postcard::to_extend(message, std::mem::take(buf)).map_err(io::Error::other)?;
    let len = u32::try_from(bytes.len() - 4).ok().filter(|&l| l <= MAX_FRAME);
    let result = match len {
        Some(len) => {
            bytes[..4].copy_from_slice(&len.to_le_bytes());
            out.write_all(&bytes).and_then(|()| out.flush())
        }
        None => Err(io::Error::new(io::ErrorKind::InvalidInput, "message too large")),
    };
    *buf = bytes;
    result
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
    postcard::from_bytes(buf).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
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

/// Command line of the host process: `--connect <socket name> --token <hex>`.
pub fn host_args(socket: &str, token: u64) -> [String; 4] {
    ["--connect".into(), socket.into(), "--token".into(), format!("{token:x}")]
}

/// Parses [`host_args`].
pub fn parse_host_args(args: &[String]) -> Option<(String, u64)> {
    match args {
        [connect, socket, token_flag, token] if connect == "--connect" && token_flag == "--token" => {
            Some((socket.clone(), u64::from_str_radix(token, 16).ok()?))
        }
        _ => None,
    }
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
    fn read_reports_eof_at_the_end() {
        let err = read_frame::<ToHost>(&mut [].as_slice(), &mut Vec::new()).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn host_args_round_trip() {
        let args = host_args("filemar-plugins-1-ab", 0xdead_beef);
        assert_eq!(parse_host_args(&args), Some(("filemar-plugins-1-ab".into(), 0xdead_beef)));
    }
}

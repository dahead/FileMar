//! Provider requests and what providers answer.

use serde::{Deserialize, Serialize};

/// What filemar asks a provider for; see `filemar_plugin_api::abi::FmProvideRequest`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProvideRequest {
    pub provider: String,
    pub kind: u32,
    pub path: String,
    pub extension: String,
    pub pixels: u32,
    pub paths: Vec<String>,
    /// `PROVIDER_FOLDER`: the virtual folder's argument.
    pub argument: String,
    /// `PROVIDER_FOLDER` and `PROVIDER_VIEWER`: `PROVIDE_FIRST`, `PROVIDE_REFRESH` (or for a viewer
    /// `PROVIDE_SAVE`); 0 for the other kinds.
    pub reason: u32,
    /// `PROVIDER_VIEWER` with `PROVIDE_SAVE`: the text to write; `PROVIDE_RESOLVE`: the typed address.
    pub text: String,
    /// `PROVIDER_FOLDER` of a folder with a scheme: the level's segments, or an entry's with its id last.
    pub segments: Vec<String>,
    /// `PROVIDE_READ` and `PROVIDE_WRITE`: where in the entry the bytes start.
    pub offset: u64,
    /// `PROVIDE_READ`: the most bytes to answer.
    pub length: u64,
    /// `PROVIDE_WRITE`: the bytes to write.
    pub bytes: super::Blob,
    /// `PROVIDE_WRITE`: `WRITE_*` flags.
    pub flags: u32,
}

/// A line of a provided document: style, level and runs (text, `SPAN_*`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DocLine {
    /// `LINE_*`.
    pub style: u32,
    pub level: u32,
    pub spans: Vec<(String, u32)>,
}

/// A provider's answer; see `filemar_plugin_api::abi::FmProvided`.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Provided {
    Image {
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    },
    Document {
        lines: Vec<DocLine>,
        wrap: bool,
        caption: String,
    },
    Rows(Vec<(String, String)>),
    /// A virtual folder's items (full paths), its status bar text and the items to select (full paths).
    Items {
        paths: Vec<String>,
        status: String,
        selected: Vec<String>,
    },
    /// A file's text for its tab; `editable`: the user may edit and save it.
    Text {
        text: String,
        editable: bool,
        caption: String,
    },
    /// The edited text or the bytes of a write were written.
    Saved,
    /// The request failed: why, in filemar's language.
    Error(String),
    /// Entries of a level (API 0.9); boxed, so the other answers stay small.
    Entries(Box<super::EntryList>),
    /// The description of a chain (API 0.9).
    Level(Box<super::Level>),
    /// The answer comes later, tied to the call's number (API 0.9).
    Pending,
    /// The chain of segments an address names (API 0.9).
    Path(Vec<String>),
    /// A message instead of entries, with the id of a command of the plugin as its button (API 0.9).
    Message {
        text: String,
        command: String,
    },
    /// Bytes of an entry (API 0.9); `end`: the entry ends with them.
    Bytes {
        bytes: super::Blob,
        end: bool,
    },
}

impl std::fmt::Debug for Provided {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Provided::Image { width, height, .. } => write!(f, "Image({width}x{height})"),
            Provided::Document { lines, .. } => write!(f, "Document({} lines)", lines.len()),
            Provided::Rows(rows) => write!(f, "Rows({rows:?})"),
            Provided::Items { paths, selected, .. } => {
                write!(f, "Items({} paths, {} selected)", paths.len(), selected.len())
            }
            Provided::Text { text, editable, .. } => write!(f, "Text({} bytes, editable: {editable})", text.len()),
            Provided::Saved => write!(f, "Saved"),
            Provided::Error(reason) => write!(f, "Error({reason:?})"),
            Provided::Entries(e) => write!(f, "Entries({} entries)", e.len()),
            Provided::Level(l) => write!(f, "Level({:?}, profile {:?})", l.title, l.profile),
            Provided::Pending => write!(f, "Pending"),
            Provided::Path(segments) => write!(f, "Path({segments:?})"),
            Provided::Message { text, command } => write!(f, "Message({text:?}, {command:?})"),
            Provided::Bytes { bytes, end } => write!(f, "Bytes({bytes:?}, end: {end})"),
        }
    }
}

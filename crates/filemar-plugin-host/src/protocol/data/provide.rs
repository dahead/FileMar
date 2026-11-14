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
    /// `PROVIDER_VIEWER` with `PROVIDE_SAVE`: the text to write.
    pub text: String,
}

/// A line of a provided document: style, level and runs (text, `SPAN_*`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DocLine {
    /// `LINE_*`.
    pub style: u32,
    pub level: u32,
    pub spans: Vec<(String, u32)>,
    /// `LINE_IMAGE`: the picture.
    pub image: Option<DocImage>,
}

/// A picture of a document: straight RGBA, `width * height * 4` bytes.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DocImage {
    pub width: u32,
    pub height: u32,
    pub rgba: super::Blob,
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
    /// The edited text was written.
    Saved,
    /// The request failed: why, in filemar's language.
    Error(String),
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
        }
    }
}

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
    /// A virtual folder's items (full paths) and its status bar text.
    Items {
        paths: Vec<String>,
        status: String,
    },
}

impl std::fmt::Debug for Provided {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Provided::Image { width, height, .. } => write!(f, "Image({width}x{height})"),
            Provided::Document { lines, .. } => write!(f, "Document({} lines)", lines.len()),
            Provided::Rows(rows) => write!(f, "Rows({rows:?})"),
            Provided::Items { paths, .. } => write!(f, "Items({} paths)", paths.len()),
        }
    }
}

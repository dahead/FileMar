//! Documents: what a preview or a file's tab shows as styled lines.

use serde::{Deserialize, Serialize};

/// A line of a document (a preview or a file's tab): style, level and runs (text, `SPAN_*`).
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

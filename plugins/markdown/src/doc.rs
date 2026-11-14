//! The styled document of a Markdown file; the preview and the file's own tab differ only in how much they read.

use crate::{read, render};
use filemar_plugin_api::{DocLine, Document, Host, LineStyle, SpanStyle};
use std::io;
use std::path::Path;

/// How much of a file is read and shown.
#[derive(Clone, Copy)]
pub struct Limits {
    /// The file is read up to this many bytes.
    pub bytes: usize,
    /// At most this many lines are shown.
    pub lines: usize,
}

/// Preview pane and quick look.
pub const PREVIEW: Limits = Limits { bytes: 256 * 1024, lines: 3000 };

/// The file's own tab (filemar takes documents of up to 20,000 lines, the note included).
pub const TAB: Limits = Limits { bytes: 4 << 20, lines: 19_990 };

/// The rendered beginning of `path`; a cut document ends with a note that only the beginning is shown.
pub fn build(host: &Host, path: &str, limits: Limits) -> io::Result<Document> {
    let (text, mut truncated) = read::text(Path::new(path), limits.bytes)?;
    let mut lines = render::markdown(&text);
    if lines.len() > limits.lines {
        lines.truncate(limits.lines);
        truncated = true;
    }
    if truncated {
        let note = host.translate("Only the beginning of the file is shown.");
        lines.push(DocLine::default());
        lines.push(DocLine { style: LineStyle::Body, spans: vec![(note, SpanStyle::Secondary)], image: None });
    }
    Ok(Document { lines, wrap: true })
}

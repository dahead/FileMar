//! What a load hands to the preview (text as styled lines, an image, a message, a native preview) and how a text of a
//! known syntax becomes styled lines.

use super::doc::{self, TextDoc};
use super::highlight::{self, CommentStyle};
use filemar_fs::path::LocalPath;
use gpui::RenderImage;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Syntax {
    Plain,
    Json,
    Markdown,
    /// Source code with this comment style.
    Code(CommentStyle),
    /// Folder or archive contents (folders highlighted).
    Listing,
    /// An aligned table (the first line is the header).
    Table,
    Hex,
}

pub(crate) enum Loaded {
    Text {
        doc: TextDoc,
        truncated: bool,
        /// Shown under the name (e.g. "3 folders, 12 files").
        caption: Option<String>,
    },
    Image {
        image: Arc<RenderImage>,
        /// Size of the decoded image (px).
        size: (u32, u32),
        /// Size of the file's image when it was scaled down for the preview.
        original: Option<(u32, u32)>,
    },
    /// Nothing to show; the text says why.
    Message(String),
    /// The system's preview handler shows the file at this path (quick look on Windows,
    /// [`filemar_platform::preview_host`]): the item itself, or the local copy of a server's file.
    Native(LocalPath),
}

/// Styled lines for `text`.
pub(crate) fn build(text: &str, syntax: Syntax) -> TextDoc {
    match syntax {
        Syntax::Plain => doc::plain(text),
        Syntax::Json => doc::json(text),
        Syntax::Markdown => doc::markdown(text),
        Syntax::Code(style) => highlight::code(text, style),
        Syntax::Listing => doc::listing(text),
        Syntax::Table => doc::table(text),
        Syntax::Hex => doc::hex(text),
    }
}

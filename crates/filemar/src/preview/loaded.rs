//! What a load hands to the preview (text as styled lines, an image, why there is none, a native preview) and how a
//! text of a known syntax becomes styled lines.

use super::doc::{self, TextDoc};
use super::highlight::{self, CommentStyle};
use crate::remote_files::MaterializeError;
use filemar_fs::path::LocalPath;
use filemar_fs::usage::Dimensions;
use filemar_i18n::{t, tf};
use gpui::RenderImage;
use std::fmt;
use std::io;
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
        size: Dimensions,
        /// Size of the file's image when it was scaled down for the preview.
        original: Option<Dimensions>,
    },
    /// Nothing to show, and why.
    Nothing(NoPreview),
    /// The system's preview handler shows the file at this path (quick look on Windows and macOS,
    /// [`filemar_platform::preview_host`]): the item itself, or the local copy of a server's file.
    Native(LocalPath),
}

/// Why an item has no preview; worded by the preview's body.
#[derive(Debug)]
pub(crate) enum NoPreview {
    /// A server's folders are not read.
    ServerFolder,
    /// A server's file larger than the preview downloads.
    ServerFileTooLarge,
    /// The server's file could not be copied here.
    ServerCopy(MaterializeError),
    /// A file inside an archive: no file the system can read.
    InArchive,
    FolderUnreadable(io::Error),
    FolderEmpty,
    ArchiveUnreadable(io::Error),
    /// No regular file (a named pipe, a device): reading it would block.
    NotAFile,
    Unreadable(io::Error),
    /// The file's image could not be shown.
    NotShowable,
}

impl fmt::Display for NoPreview {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            NoPreview::ServerFolder => t("preview.server_folder").to_owned(),
            NoPreview::ServerFileTooLarge => t("preview.server_file_too_large").to_owned(),
            NoPreview::ServerCopy(e) => tf!("common.cannot_read_file", e),
            NoPreview::InArchive => t("preview.archive_item").to_owned(),
            NoPreview::FolderUnreadable(e) => tf!("preview.cannot_read_folder", e),
            NoPreview::FolderEmpty => t("common.folder_empty").to_owned(),
            NoPreview::ArchiveUnreadable(e) => tf!("preview.cannot_read_archive", e),
            NoPreview::NotAFile => t("common.not_regular_file").to_owned(),
            NoPreview::Unreadable(e) => tf!("common.cannot_read_file", e),
            NoPreview::NotShowable => t("preview.no_preview_available").to_owned(),
        };
        f.write_str(&text)
    }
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

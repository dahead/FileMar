//! Requests about files (API 0.9): what filemar asks a plugin about the files of the types its providers
//! ([`super::FmProvider`]) are registered for, and how the plugin answers.
//!
//! As the requests about nodes, each is a function of its own in the plugin's table ([`super::FmPluginApi`]) with a
//! struct of its own, and each is a **job**: the plugin answers it with the host's answer function for that
//! request – during the call or later, from any thread:
//!
//! | Request | Asks for | Answer |
//! |---|---|---|
//! | `icon` ([`FmIconRequest`]) | the icon of a file type | [`super::FmHostApi::answer_image`] |
//! | `thumbnail` ([`FmThumbnailRequest`]) | the thumbnail of a file | [`super::FmHostApi::answer_image`] |
//! | `preview` ([`FmPreviewRequest`]) | the preview of a file | [`super::FmHostApi::answer_image`] or [`super::FmHostApi::answer_document`] |
//! | `properties` ([`FmPropertiesRequest`]) | the rows of a Properties section | [`super::FmHostApi::answer_rows`] |
//! | `viewer` ([`FmViewerRequest`]) | what a file's own tab shows | [`super::FmHostApi::answer_text`] or [`super::FmHostApi::answer_document`] |
//! | `save` ([`FmSaveRequest`]) | to write the text edited in a file's tab | [`super::FmHostApi::answer_done`] |
//!
//! Every request can fail with [`super::FmHostApi::answer_error`]; an answer of another request's kind is refused
//! (`INVALID_ARGUMENT`). The request function returns `OK` when the plugin took the request; any other status
//! ends the job without an answer, and so does a function the plugin leaves null: filemar shows its own icon,
//! thumbnail or preview, no section, and says that the plugin did not answer in a file's tab.
//!
//! What a request is about is named by its `path`: the full path of a real file or folder, or the path of a node
//! with contents – of this plugin or another one – which is asked about by the same rule: the provider is found
//! by the extension of the node's label. A provider reads either with [`super::FmHostApi::read`] (a node of the
//! plugin's own it may read itself), so it need not tell them apart; [`super::FmHostApi::node_address`] does.
//! Where no plugin answers for a node and its type allows reading ([`super::CAN_READ`]), filemar's own previews,
//! thumbnails and text viewer work on what the node holds; the Properties of a node show what it has – its label,
//! the label of its type, its address and its values under the titles of their fields – and below that the
//! sections of the providers.
//!
//! A plugin built for API 0.8 is asked the same through [`super::FmPluginApi::provide`], about real files only.

use super::{FmDocLine, FmStr, FmStrList};

/// The icon of the file type `extension`: asked once per extension and size, kept for the session.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmIconRequest {
    pub size: usize,
    pub job: u64,
    /// Id of the plugin's provider.
    pub provider: FmStr,
    /// Lowercase, without the dot.
    pub extension: FmStr,
    /// The size filemar draws the icon at, in pixels (hand over at least that, up to 4 times).
    pub pixels: u32,
}

/// The thumbnail of the file `path`, asked when a list shows thumbnails.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmThumbnailRequest {
    pub size: usize,
    pub job: u64,
    pub provider: FmStr,
    /// Full path of the file, or the path of a node with contents.
    pub path: FmStr,
    /// The size filemar draws the thumbnail at, in pixels (hand over at least that, up to 4 times).
    pub pixels: u32,
}

/// The preview of the file or folder `path` for the preview pane and quick look.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmPreviewRequest {
    pub size: usize,
    pub job: u64,
    pub provider: FmStr,
    pub path: FmStr,
}

/// The rows of the provider's section of the Properties dialog for the item `path`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmPropertiesRequest {
    pub size: usize,
    pub job: u64,
    pub provider: FmStr,
    /// The item on the shown page.
    pub path: FmStr,
    /// Every item the dialog shows (full paths), `path` among them.
    pub paths: FmStrList,
}

/// What the tab of the file `path` shows.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmViewerRequest {
    pub size: usize,
    pub job: u64,
    pub provider: FmStr,
    pub path: FmStr,
    /// 0: the tab opens; 1: it shows the file already and the user reloads it.
    pub refresh: u32,
}

/// Writes `text`, edited in the tab of the file `path`, to that file.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmSaveRequest {
    pub size: usize,
    pub job: u64,
    pub provider: FmStr,
    pub path: FmStr,
    /// The whole text, at most [`super::TEXT_MAX_BYTES`].
    pub text: FmStr,
}

/// An image ([`super::FmHostApi::answer_image`]), borrowed for the call.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmImage {
    pub size: usize,
    /// 1 to [`super::IMAGE_MAX_SIZE`].
    pub width: u32,
    pub height: u32,
    /// Straight RGBA, `width * height * 4` bytes.
    pub rgba: *const u8,
}

/// A styled document ([`super::FmHostApi::answer_document`]), borrowed for the call.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmDocument {
    pub size: usize,
    pub lines: *const FmDocLine,
    pub line_count: usize,
    /// 1: long lines wrap.
    pub wrap: u32,
    /// Shown under the item's name in the preview and in the bar of a file's tab (e.g. `"12 pages"`); may be empty.
    pub caption: FmStr,
}

/// The text of a file for its tab ([`super::FmHostApi::answer_text`]), borrowed for the call.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmText {
    pub size: usize,
    /// At most [`super::TEXT_MAX_BYTES`].
    pub text: FmStr,
    /// 1: the user may switch the text to editing and save it ([`FmSaveRequest`]).
    pub editable: u32,
    /// Shown in the tab's bar (e.g. `"UTF-8"`); may be empty.
    pub caption: FmStr,
}

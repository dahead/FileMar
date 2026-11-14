//! Providers: filemar asks a plugin for an icon, a thumbnail, a preview, a Properties section or the content of a
//! file's tab ([`super::FmPluginApi::provide`]) and the plugin hands back an image, a styled document, label / value
//! rows or a text (and saves the edited text). A provider is called on the plugin's thread like a command and must
//! answer quickly. Virtual folders are asked the same way ([`super::vfs`]).

use super::{FmStr, FmStrList};
use std::ffi::c_void;

/// What filemar asks a provider for.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmProvideRequest {
    pub size: usize,
    /// Id of the plugin's provider.
    pub provider: FmStr,
    /// `PROVIDER_*` (the provider's kind).
    pub kind: u32,
    /// Full path of the file or folder; empty for `PROVIDER_ICON` (a file type, not a file).
    pub path: FmStr,
    /// Lowercase extension without the dot; may be empty.
    pub extension: FmStr,
    /// Icons and thumbnails: the size filemar draws it at, in pixels (hand over at least that, up to 4 times).
    pub pixels: u32,
    /// `PROVIDER_PROPERTIES`: every item the dialog shows (`path` is the one on the shown page).
    pub paths: FmStrList,
    /// `PROVIDER_FOLDER`: the argument of the virtual folder's path (after its id and `/`); may be empty.
    pub argument: FmStr,
    /// `PROVIDER_FOLDER`: `PROVIDE_FIRST` or `PROVIDE_REFRESH` (API 0.5); `PROVIDER_VIEWER`: also `PROVIDE_SAVE`
    /// (API 0.7); 0 for the other kinds.
    pub reason: u32,
    /// `PROVIDER_VIEWER` with `PROVIDE_SAVE`: the whole text to write (API 0.7); `PROVIDE_RESOLVE`: the typed
    /// address (API 0.9); empty otherwise.
    pub text: FmStr,
    /// `PROVIDER_FOLDER` of a folder with a scheme (API 0.9): the level's chain of segments (`argument` is empty);
    /// for `PROVIDE_RESOLVE` the level the typed text is relative to.
    pub segments: FmStrList,
    /// API 0.9: the request's job, never 0: the number that ties a later answer ([`super::DATA_PENDING`],
    /// [`super::FmHostApi::job_answer`]), progress ([`super::FmHostApi::job_progress`]) and
    /// [`super::EVENT_JOB_CANCELLED`] to this request. A request about a virtual file system may answer later.
    pub job: u64,
    /// [`super::PROVIDE_READ`] and [`super::PROVIDE_WRITE`] (API 0.9): where in the entry the bytes start.
    pub offset: u64,
    /// [`super::PROVIDE_READ`]: the most bytes to answer.
    pub length: u64,
    /// [`super::PROVIDE_WRITE`]: the bytes to write, borrowed for the call.
    pub bytes: *const u8,
    pub byte_count: usize,
    /// [`super::PROVIDE_WRITE`]: `WRITE_*` flags.
    pub flags: u32,
}

/// [`FmProvideRequest::reason`]: a list shows the virtual folder for the first time (navigating to it, also back
/// and forward). The plugin may preselect items ([`FmProvided::selected`]).
pub const PROVIDE_FIRST: u32 = 1;
/// The list shows the folder already and reads it again (the user refreshed it, the plugin called `refresh`, or a
/// file operation touched its items). filemar keeps the user's selection minus the items that are gone.
pub const PROVIDE_REFRESH: u32 = 2;
/// `PROVIDER_VIEWER` (API 0.7): the user saves the edited text ([`FmProvideRequest::text`]); the plugin writes it to
/// `path` and answers [`DATA_SAVED`], or [`DATA_ERROR`] with the reason.
pub const PROVIDE_SAVE: u32 = 3;

/// [`FmProvided::kind`]: nothing to show (filemar uses its own).
pub const DATA_NONE: u32 = 0;
/// An image: `width`, `height`, `rgba` (straight RGBA, as [`super::FmIcon`]; up to 4096 × 4096).
pub const DATA_IMAGE: u32 = 1;
/// A document: `lines`.
pub const DATA_DOCUMENT: u32 = 2;
/// Label / value rows: `rows`.
pub const DATA_ROWS: u32 = 3;
/// The items of a virtual folder: `items` (full paths; paths that do not exist are left out), `caption` (shown in
/// the status bar while the folder is shown) and `selected` (API 0.5).
pub const DATA_ITEMS: u32 = 4;
/// The text of a file for its tab (`PROVIDER_VIEWER`, API 0.7): `text` (up to [`TEXT_MAX_BYTES`]), `flags`
/// ([`TEXT_EDITABLE`]) and `caption` (shown in the tab's bar, e.g. `"UTF-8"`).
pub const DATA_TEXT: u32 = 5;
/// What the request handed over was written: the text (`PROVIDE_SAVE`, API 0.7), the bytes
/// ([`super::PROVIDE_WRITE`], API 0.9).
pub const DATA_SAVED: u32 = 6;
/// The request failed (API 0.7): `caption` says why, in filemar's language; filemar shows it to the user.
pub const DATA_ERROR: u32 = 7;

/// [`FmProvided::flags`] of `DATA_TEXT`: the user may switch the text to editing and save it.
pub const TEXT_EDITABLE: u32 = 1 << 0;
/// Largest text of `DATA_TEXT` and of a save, in bytes.
pub const TEXT_MAX_BYTES: usize = 16 << 20;

/// Largest width and height of a provided image in pixels.
pub const IMAGE_MAX_SIZE: u32 = 4096;

/// [`FmDocLine::style`]: proportional body text.
pub const LINE_BODY: u32 = 0;
/// Monospace text (code, logs).
pub const LINE_MONO: u32 = 1;
/// A heading; `level` 1–6.
pub const LINE_HEADING: u32 = 2;
/// A list item; `level`: indentation in steps (0–8).
pub const LINE_BULLET: u32 = 3;
/// A quote.
pub const LINE_QUOTE: u32 = 4;
/// A line of a code block (monospace on a tinted background).
pub const LINE_CODE: u32 = 5;

/// [`FmDocSpan::style`]: normal text.
pub const SPAN_TEXT: u32 = 0;
/// Less important text.
pub const SPAN_SECONDARY: u32 = 1;
/// Highlighted text (links, emphasis) in the theme's accent color.
pub const SPAN_ACCENT: u32 = 2;
/// Inline code.
pub const SPAN_CODE: u32 = 3;
/// Syntax colors: keywords, strings, numbers, comments.
pub const SPAN_KEYWORD: u32 = 4;
pub const SPAN_STRING: u32 = 5;
pub const SPAN_NUMBER: u32 = 6;
pub const SPAN_COMMENT: u32 = 7;

/// A run of text in one style.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmDocSpan {
    pub size: usize,
    /// No line breaks.
    pub text: FmStr,
    /// `SPAN_*`.
    pub style: u32,
}

/// A line of a document.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmDocLine {
    pub size: usize,
    /// `LINE_*`.
    pub style: u32,
    pub level: u32,
    pub spans: *const FmDocSpan,
    pub span_count: usize,
}

/// A row of a Properties section.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmRow {
    pub size: usize,
    pub label: FmStr,
    pub value: FmStr,
}

/// A provider's answer; everything is borrowed for the sink call (the host copies it).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmProvided {
    pub size: usize,
    /// `DATA_*`.
    pub kind: u32,
    pub width: u32,
    pub height: u32,
    pub rgba: *const u8,
    pub lines: *const FmDocLine,
    pub line_count: usize,
    /// 1: long lines of the document wrap.
    pub wrap: u32,
    pub rows: *const FmRow,
    pub row_count: usize,
    /// Shown under the item's name in the preview (e.g. `"12 pages"`), or in the status bar for `DATA_ITEMS`; may be
    /// empty.
    pub caption: FmStr,
    /// `DATA_ITEMS`: full paths.
    pub items: FmStrList,
    /// `DATA_ITEMS`: full paths of items to select once they are shown, replacing the selection; empty: none (API
    /// 0.5). Usually sent for `PROVIDE_FIRST` only: on a refresh it replaces the user's selection.
    pub selected: FmStrList,
    /// `DATA_TEXT`: the file's text (API 0.7).
    pub text: FmStr,
    /// `DATA_TEXT`: `TEXT_*` flags (API 0.7); `DATA_BYTES`: [`super::BYTES_END`] (API 0.9).
    pub flags: u32,
    /// `DATA_ENTRIES` (API 0.9): the entries ([`super::FmEntry`]).
    pub entries: *const super::FmEntry,
    pub entry_count: usize,
    /// `DATA_LEVEL` (API 0.9): the description.
    pub level: *const super::FmLevel,
    /// `DATA_PATH`: the chain of segments (API 0.9).
    pub segments: FmStrList,
    /// `DATA_MESSAGE`: the id of a command of the plugin, shown as a button; empty: none (API 0.9).
    pub command: FmStr,
    /// `DATA_BYTES` (API 0.9): the bytes of an entry, at most [`super::STREAM_CHUNK_MAX`].
    pub bytes: *const u8,
    pub byte_count: usize,
}

/// Receives a provider's answer.
pub type FmProvideSink = unsafe extern "C" fn(user: *mut c_void, data: *const FmProvided);

//! Providers: filemar asks a plugin for an icon, a thumbnail, a preview or a Properties section
//! ([`super::FmPluginApi::provide`]) and the plugin hands back an image, a styled document or label / value rows.
//! A provider is called on the plugin's thread like a command and must answer quickly.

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
    /// `PROVIDER_FOLDER`: `PROVIDE_FIRST` or `PROVIDE_REFRESH` (API 0.5); 0 for the other kinds.
    pub reason: u32,
}

/// [`FmProvideRequest::reason`]: a list shows the virtual folder for the first time (navigating to it, also back
/// and forward). The plugin may preselect items ([`FmProvided::selected`]).
pub const PROVIDE_FIRST: u32 = 1;
/// The list shows the folder already and reads it again (the user refreshed it, the plugin called `refresh`, or a
/// file operation touched its items). filemar keeps the user's selection minus the items that are gone.
pub const PROVIDE_REFRESH: u32 = 2;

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
}

/// Receives a provider's answer.
pub type FmProvideSink = unsafe extern "C" fn(user: *mut c_void, data: *const FmProvided);

//! Documents (API 0.9): the styled lines a preview or a file's tab shows ([`super::FmDocument`]), and the rows of a
//! Properties section ([`super::FmRow`]).

use super::FmStr;

/// Largest text a file's tab shows ([`super::FmText`]) and of a save, in bytes.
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
/// A picture (API 0.9): [`FmDocLine::image`], drawn at its size and scaled down where the view is narrower; the
/// spans are its caption below it (may be none).
pub const LINE_IMAGE: u32 = 6;
/// Most bytes of pixels the images of one document hold together.
pub const DOC_IMAGES_MAX_BYTES: usize = 64 << 20;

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
    /// [`LINE_IMAGE`]: the picture, borrowed for the call; null for every other style (API 0.9). A document has
    /// no tables: rows and columns are nodes with fields, shown in a list.
    pub image: *const super::FmImage,
}

/// A row of a Properties section.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmRow {
    pub size: usize,
    pub label: FmStr,
    pub value: FmStr,
}

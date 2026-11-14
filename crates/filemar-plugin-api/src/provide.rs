//! Providers in the Rust SDK: what filemar asks ([`ProvideRequest`]) and what a plugin hands back ([`Provided`]).

use crate::ProviderKind;
use crate::abi::{self, FmDocLine, FmDocSpan, FmProvideRequest, FmProvideSink, FmProvided, FmRow, FmStr, FmStrList};
use crate::vfs::{Entry, LevelInfo};
use std::ffi::c_void;

/// What filemar asks one of the plugin's providers for.
#[derive(Clone, Debug)]
pub struct ProvideRequest<'a> {
    /// Id of the provider.
    pub provider: &'a str,
    pub kind: ProviderKind,
    /// Full path of the file or folder; empty for an icon (a file type).
    pub path: &'a str,
    /// Lowercase extension without the dot.
    pub extension: &'a str,
    /// Icons and thumbnails: the size filemar draws at, in pixels.
    pub pixels: u32,
    /// Properties: every item the dialog shows.
    pub paths: Vec<&'a str>,
    /// A virtual folder ([`ProviderKind::Folder`]): the argument of its path; may be empty. `provider` is the
    /// folder's id, `path` its whole path.
    pub argument: &'a str,
    /// A virtual folder or a file's tab: why filemar asks (API 0.5; [`ProvideReason::Save`] API 0.7); `None` for the
    /// other kinds.
    pub reason: Option<ProvideReason>,
    /// A file's tab with [`ProvideReason::Save`]: the whole text to write to `path` (API 0.7); with
    /// [`ProvideReason::Resolve`] the typed address (API 0.9); empty otherwise.
    pub text: &'a str,
    /// A virtual folder with a scheme (API 0.9): the level's chain of segments; with [`ProvideReason::Resolve`] the
    /// level the typed text is relative to (empty for an address with the scheme).
    pub segments: Vec<&'a str>,
    /// API 0.9: the request's job, which ties a later answer ([`Provided::Pending`], [`crate::Host::job_answer`]),
    /// progress ([`crate::Host::job_progress`]) and [`crate::Event::JobCancelled`] to this request.
    pub job: u64,
    /// [`ProvideReason::Read`] and [`ProvideReason::Write`] (API 0.9): where in the entry the bytes start.
    pub offset: u64,
    /// [`ProvideReason::Read`]: the most bytes to answer.
    pub length: u64,
    /// [`ProvideReason::Write`]: the bytes to write.
    pub bytes: &'a [u8],
    /// [`ProvideReason::Write`]: how to write them.
    pub write: WriteFlags,
}

/// How a write treats the entry ([`ProvideRequest::write`]; see the `WRITE_*` flags of [`crate::abi::stream`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WriteFlags {
    /// The entry may be missing: create it.
    pub create: bool,
    /// What the entry held before goes: it ends where the written bytes end.
    pub truncate: bool,
    /// The last write: commit what was written.
    pub finish: bool,
    /// filemar gives the entry up: drop what was written since the first write (no bytes come with it).
    pub discard: bool,
}

/// Why filemar asks for the items of a virtual folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProvideReason {
    /// A list shows the folder for the first time: `selected` of [`Provided::Items`] preselects items.
    First,
    /// The list reads it again (refresh, `Host::refresh`, a file operation on its items); filemar keeps the user's
    /// selection. For a file's tab: the user reloads the file.
    Refresh,
    /// A file's tab (API 0.7): the user saves the edited text ([`ProvideRequest::text`]). Write it to the file and
    /// answer [`Provided::Saved`], or [`Provided::Error`] with the reason.
    Save,
    /// A virtual folder with a scheme (API 0.9): the user typed [`ProvideRequest::text`] into the address bar.
    /// Answer [`Provided::Path`] with the chain it names, [`Provided::Error`], or [`Provided::Pending`] and later
    /// [`crate::Host::job_answer`].
    Resolve,
    /// A virtual folder with a scheme (API 0.9): the description of the chain [`ProvideRequest::segments`] – a
    /// level a list visits, or an entry whose address text filemar needs. Answer [`Provided::Level`], `None` (every
    /// field at its default), [`Provided::Error`], or [`Provided::Pending`] and later [`crate::Host::job_answer`].
    Level,
    /// A virtual file system (API 0.9): the metadata of the entry [`ProvideRequest::segments`]. Answer
    /// [`Provided::Entries`] with that one entry, or [`Provided::Error`].
    Stat,
    /// Up to [`ProvideRequest::length`] bytes of the entry from [`ProvideRequest::offset`] (API 0.9). Answer
    /// [`Provided::Bytes`] or [`Provided::Error`].
    Read,
    /// Write [`ProvideRequest::bytes`] into the entry at [`ProvideRequest::offset`] as [`ProvideRequest::write`]
    /// says (API 0.9). Answer [`Provided::Saved`] or [`Provided::Error`].
    Write,
}

impl<'a> ProvideRequest<'a> {
    /// # Safety
    /// `raw` must be null or point to a valid request whose strings live for `'a`.
    pub(crate) unsafe fn from_raw(raw: *const FmProvideRequest) -> Option<ProvideRequest<'a>> {
        // SAFETY: the caller guarantees a valid pointer; `size` is read first.
        unsafe {
            if raw.is_null() || (*raw).size < size_of::<FmProvideRequest>() {
                return None;
            }
            let r = *raw;
            let kind = match r.kind {
                abi::PROVIDER_ICON => ProviderKind::Icon,
                abi::PROVIDER_THUMBNAIL => ProviderKind::Thumbnail,
                abi::PROVIDER_PREVIEW => ProviderKind::Preview,
                abi::PROVIDER_PROPERTIES => ProviderKind::Properties,
                abi::PROVIDER_FOLDER => ProviderKind::Folder,
                abi::PROVIDER_VIEWER => ProviderKind::Viewer,
                _ => return None,
            };
            Some(ProvideRequest {
                provider: r.provider.as_str().ok()?,
                kind,
                path: r.path.as_str().ok()?,
                extension: r.extension.as_str().ok()?,
                pixels: r.pixels,
                paths: r.paths.as_slice().iter().filter_map(|p| p.as_str().ok()).collect(),
                argument: r.argument.as_str().ok()?,
                reason: match r.reason {
                    abi::PROVIDE_FIRST => Some(ProvideReason::First),
                    abi::PROVIDE_REFRESH => Some(ProvideReason::Refresh),
                    abi::PROVIDE_SAVE => Some(ProvideReason::Save),
                    abi::PROVIDE_RESOLVE => Some(ProvideReason::Resolve),
                    abi::PROVIDE_LEVEL => Some(ProvideReason::Level),
                    abi::PROVIDE_STAT => Some(ProvideReason::Stat),
                    abi::PROVIDE_READ => Some(ProvideReason::Read),
                    abi::PROVIDE_WRITE => Some(ProvideReason::Write),
                    _ => None,
                },
                text: r.text.as_str().ok()?,
                segments: r.segments.as_slice().iter().filter_map(|p| p.as_str().ok()).collect(),
                job: r.job,
                offset: r.offset,
                length: r.length,
                bytes: if r.bytes.is_null() { &[] } else { std::slice::from_raw_parts(r.bytes, r.byte_count) },
                write: WriteFlags {
                    create: r.flags & abi::WRITE_CREATE != 0,
                    truncate: r.flags & abi::WRITE_TRUNCATE != 0,
                    finish: r.flags & abi::WRITE_FINISH != 0,
                    discard: r.flags & abi::WRITE_DISCARD != 0,
                },
            })
        }
    }
}

/// How a line of a [`Document`] is set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineStyle {
    #[default]
    Body,
    Mono,
    /// Level 1–6.
    Heading(u8),
    /// Indentation steps (0–8).
    Bullet(u8),
    Quote,
    Code,
}

/// How a run of text is set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum SpanStyle {
    #[default]
    Text = abi::SPAN_TEXT,
    Secondary = abi::SPAN_SECONDARY,
    Accent = abi::SPAN_ACCENT,
    Code = abi::SPAN_CODE,
    Keyword = abi::SPAN_KEYWORD,
    String = abi::SPAN_STRING,
    Number = abi::SPAN_NUMBER,
    Comment = abi::SPAN_COMMENT,
}

/// A line of a [`Document`]: runs of text (no line breaks) in their styles.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DocLine {
    pub style: LineStyle,
    pub spans: Vec<(String, SpanStyle)>,
}

impl DocLine {
    /// A line of one run.
    pub fn new(style: LineStyle, text: impl Into<String>) -> DocLine {
        DocLine { style, spans: vec![(text.into(), SpanStyle::Text)] }
    }
}

/// A styled document for the preview.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Document {
    pub lines: Vec<DocLine>,
    /// Long lines wrap.
    pub wrap: bool,
}

/// What a provider hands back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Provided {
    /// Straight RGBA, `width * height * 4` bytes.
    Image { width: u32, height: u32, rgba: Vec<u8> },
    /// A document; `caption` is shown under the item's name.
    Document { document: Document, caption: String },
    /// Label / value rows of a Properties section.
    Rows(Vec<(String, String)>),
    /// The items of a virtual folder: full paths (missing ones are left out), a status bar text, and full paths of
    /// items to select once shown (API 0.5; usually only for [`ProvideReason::First`]).
    Items { paths: Vec<String>, status: String, selected: Vec<String> },
    /// The text of a file for its tab (API 0.7; up to [`abi::TEXT_MAX_BYTES`]): `editable` lets the user switch it to
    /// editing and save it; `caption` is shown in the tab's bar (e.g. `"UTF-8"`).
    Text { text: String, editable: bool, caption: String },
    /// The edited text ([`ProvideReason::Save`], API 0.7) or the bytes ([`ProvideReason::Write`], API 0.9) were
    /// written.
    Saved,
    /// The request failed (API 0.7): why, in filemar's language – filemar shows it to the user.
    Error(String),
    /// Entries of a level of a virtual folder with a scheme (API 0.9), and nothing else.
    Entries(Vec<Entry>),
    /// The description of a chain ([`ProvideReason::Level`], API 0.9).
    Level(LevelInfo),
    /// The answer comes later (API 0.9): [`crate::Host::job_answer`] with the request's [`ProvideRequest::job`].
    Pending,
    /// The chain of segments an address names ([`ProvideReason::Resolve`], API 0.9).
    Path(Vec<String>),
    /// A message instead of entries (API 0.9), e.g. "Not connected", with the id of one of the plugin's commands
    /// shown as a button below it (empty: none).
    Message { text: String, command: String },
    /// Bytes of an entry ([`ProvideReason::Read`], API 0.9), at most [`abi::STREAM_CHUNK_MAX`]; `end`: the entry
    /// ends with them.
    Bytes { bytes: Vec<u8>, end: bool },
}

/// Hands `data` to the host's sink.
///
/// # Safety
/// `sink` and `user` must be the host's, valid for this call.
pub(crate) unsafe fn hand_over(data: &Provided, user: *mut c_void, sink: FmProvideSink) {
    // SAFETY: guaranteed by the caller; `raw` and everything it points to live until the sink returns.
    with_raw(data, |raw| unsafe { sink(user, raw) });
}

/// Calls `f` with `data` in the ABI's form, everything it points to alive for the call; `None` (without calling
/// `f`) for an image whose pixels do not match its size.
pub(crate) fn with_raw<R>(data: &Provided, f: impl FnOnce(&FmProvided) -> R) -> Option<R> {
    let mut raw = FmProvided {
        size: size_of::<FmProvided>(),
        kind: abi::DATA_NONE,
        width: 0,
        height: 0,
        rgba: std::ptr::null(),
        lines: std::ptr::null(),
        line_count: 0,
        wrap: 0,
        rows: std::ptr::null(),
        row_count: 0,
        caption: FmStr::EMPTY,
        items: FmStrList::EMPTY,
        selected: FmStrList::EMPTY,
        text: FmStr::EMPTY,
        flags: 0,
        entries: std::ptr::null(),
        entry_count: 0,
        level: std::ptr::null(),
        segments: FmStrList::EMPTY,
        command: FmStr::EMPTY,
        bytes: std::ptr::null(),
        byte_count: 0,
    };
    // Kept alive until `f` returned.
    let (mut spans, mut lines, mut rows): (Vec<Vec<FmDocSpan>>, Vec<FmDocLine>, Vec<FmRow>) = Default::default();
    let (mut items, mut selection): (Vec<FmStr>, Vec<FmStr>) = Default::default();
    let (mut entries, mut level) = (None, None);
    let strs = |list: &[String]| -> Vec<FmStr> { list.iter().map(|p| FmStr::new(p)).collect() };
    match data {
        Provided::Image { width, height, rgba } => {
            if (*width as usize) * (*height as usize) * 4 != rgba.len() {
                return None;
            }
            (raw.kind, raw.width, raw.height, raw.rgba) = (abi::DATA_IMAGE, *width, *height, rgba.as_ptr());
        }
        Provided::Document { document, caption } => {
            spans = document
                .lines
                .iter()
                .map(|l| {
                    l.spans
                        .iter()
                        .map(|(t, s)| FmDocSpan { size: size_of::<FmDocSpan>(), text: FmStr::new(t), style: *s as u32 })
                        .collect()
                })
                .collect();
            lines = document.lines.iter().zip(&spans).map(|(l, s)| doc_line(l.style, s)).collect();
            (raw.kind, raw.lines, raw.line_count) = (abi::DATA_DOCUMENT, lines.as_ptr(), lines.len());
            (raw.wrap, raw.caption) = (u32::from(document.wrap), FmStr::new(caption));
        }
        Provided::Rows(r) => {
            let row = |(l, v): &(String, String)| FmRow {
                size: size_of::<FmRow>(),
                label: FmStr::new(l),
                value: FmStr::new(v),
            };
            rows = r.iter().map(row).collect();
            (raw.kind, raw.rows, raw.row_count) = (abi::DATA_ROWS, rows.as_ptr(), rows.len());
        }
        Provided::Items { paths, status, selected } => {
            (items, selection) = (strs(paths), strs(selected));
            (raw.kind, raw.items, raw.caption) = (abi::DATA_ITEMS, FmStrList::new(&items), FmStr::new(status));
            raw.selected = FmStrList::new(&selection);
        }
        Provided::Text { text, editable, caption } => {
            (raw.kind, raw.text, raw.caption) = (abi::DATA_TEXT, FmStr::new(text), FmStr::new(caption));
            raw.flags = if *editable { abi::TEXT_EDITABLE } else { 0 };
        }
        Provided::Saved => raw.kind = abi::DATA_SAVED,
        Provided::Error(reason) => (raw.kind, raw.caption) = (abi::DATA_ERROR, FmStr::new(reason)),
        Provided::Entries(e) => {
            let list = entries.insert(crate::vfs::raw_entries(e));
            (raw.kind, raw.entries, raw.entry_count) = (abi::DATA_ENTRIES, list.entries.as_ptr(), list.entries.len());
        }
        Provided::Level(l) => {
            let l = level.insert(crate::vfs::raw_level(l));
            (raw.kind, raw.level) = (abi::DATA_LEVEL, &raw const l.level);
        }
        Provided::Pending => raw.kind = abi::DATA_PENDING,
        Provided::Path(segments) => {
            items = strs(segments);
            (raw.kind, raw.segments) = (abi::DATA_PATH, FmStrList::new(&items));
        }
        Provided::Message { text, command } => {
            (raw.kind, raw.caption, raw.command) = (abi::DATA_MESSAGE, FmStr::new(text), FmStr::new(command));
        }
        Provided::Bytes { bytes, end } => {
            (raw.kind, raw.bytes, raw.byte_count) = (abi::DATA_BYTES, bytes.as_ptr(), bytes.len());
            raw.flags = if *end { abi::BYTES_END } else { 0 };
        }
    }
    let result = f(&raw);
    drop((spans, lines, rows, items, selection, entries, level));
    Some(result)
}

fn doc_line(style: LineStyle, spans: &[FmDocSpan]) -> FmDocLine {
    let (style, level) = match style {
        LineStyle::Body => (abi::LINE_BODY, 0),
        LineStyle::Mono => (abi::LINE_MONO, 0),
        LineStyle::Heading(l) => (abi::LINE_HEADING, u32::from(l)),
        LineStyle::Bullet(l) => (abi::LINE_BULLET, u32::from(l)),
        LineStyle::Quote => (abi::LINE_QUOTE, 0),
        LineStyle::Code => (abi::LINE_CODE, 0),
    };
    FmDocLine { size: size_of::<FmDocLine>(), style, level, spans: spans.as_ptr(), span_count: spans.len() }
}

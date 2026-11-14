//! Providers in the Rust SDK: what filemar asks ([`ProvideRequest`]) and what a plugin hands back ([`Provided`]).

use crate::ProviderKind;
use crate::abi::{self, FmDocLine, FmDocSpan, FmProvideRequest, FmProvideSink, FmProvided, FmRow, FmStr, FmStrList};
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
    /// A file's tab with [`ProvideReason::Save`]: the whole text to write to `path` (API 0.7); empty otherwise.
    pub text: &'a str,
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
                    _ => None,
                },
                text: r.text.as_str().ok()?,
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
    /// A picture ([`DocLine::image`]); the line's spans are its caption.
    Image,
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
    /// The picture of a line of the style [`LineStyle::Image`]; `None` for every other style.
    pub image: Option<crate::Image>,
}

impl DocLine {
    /// A line of one run.
    pub fn new(style: LineStyle, text: impl Into<String>) -> DocLine {
        DocLine { style, spans: vec![(text.into(), SpanStyle::Text)], image: None }
    }

    /// A picture with `caption` below it (empty: none).
    pub fn picture(image: crate::Image, caption: impl Into<String>) -> DocLine {
        let caption: String = caption.into();
        let spans = if caption.is_empty() { Vec::new() } else { vec![(caption, SpanStyle::Secondary)] };
        DocLine { style: LineStyle::Image, spans, image: Some(image) }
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
    /// The edited text was written ([`ProvideReason::Save`], API 0.7).
    Saved,
    /// The request failed (API 0.7): why, in filemar's language – filemar shows it to the user.
    Error(String),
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
    };
    // Kept alive until `f` returned.
    let (mut lines, mut rows): (AbiLines, Vec<FmRow>) = Default::default();
    let (mut items, mut selection): (Vec<FmStr>, Vec<FmStr>) = Default::default();
    let strs = |list: &[String]| -> Vec<FmStr> { list.iter().map(|p| FmStr::new(p)).collect() };
    match data {
        Provided::Image { width, height, rgba } => {
            if (*width as usize) * (*height as usize) * 4 != rgba.len() {
                return None;
            }
            (raw.kind, raw.width, raw.height, raw.rgba) = (abi::DATA_IMAGE, *width, *height, rgba.as_ptr());
        }
        Provided::Document { document, caption } => {
            lines = AbiLines::new(document);
            (raw.kind, raw.lines, raw.line_count) = (abi::DATA_DOCUMENT, lines.lines.as_ptr(), lines.lines.len());
            (raw.wrap, raw.caption) = (u32::from(document.wrap), FmStr::new(caption));
        }
        Provided::Rows(r) => {
            rows = abi_rows(r);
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
    }
    let result = f(&raw);
    drop((lines, rows, items, selection));
    Some(result)
}

/// The lines of a document in the ABI's form; they point into the document, which must outlive them.
#[derive(Default)]
pub(crate) struct AbiLines {
    /// What `lines` point to.
    _spans: Vec<Vec<FmDocSpan>>,
    /// The pictures the lines point to (one per line; unused for a line without one).
    _images: Vec<abi::FmImage>,
    pub(crate) lines: Vec<FmDocLine>,
}

impl AbiLines {
    pub(crate) fn new(document: &Document) -> AbiLines {
        let span = |(text, style): &(String, SpanStyle)| FmDocSpan {
            size: size_of::<FmDocSpan>(),
            text: FmStr::new(text),
            style: *style as u32,
        };
        let spans: Vec<Vec<FmDocSpan>> = document.lines.iter().map(|l| l.spans.iter().map(span).collect()).collect();
        // A picture whose pixels do not fit its size is left out: the line shows its caption.
        let fits = |i: &&crate::Image| i.rgba.len() == i.width as usize * i.height as usize * 4 && !i.rgba.is_empty();
        let image = |l: &DocLine| {
            let picture = l.image.as_ref().filter(|_| l.style == LineStyle::Image).filter(fits);
            abi::FmImage {
                size: size_of::<abi::FmImage>(),
                width: picture.map_or(0, |i| i.width),
                height: picture.map_or(0, |i| i.height),
                rgba: picture.map_or(std::ptr::null(), |i| i.rgba.as_ptr()),
            }
        };
        let images: Vec<abi::FmImage> = document.lines.iter().map(image).collect();
        let lines = document.lines.iter().zip(&spans).zip(&images).map(|((l, s), i)| doc_line(l.style, s, i)).collect();
        AbiLines { _spans: spans, _images: images, lines }
    }
}

/// Label / value rows in the ABI's form; they point into `rows`.
pub(crate) fn abi_rows(rows: &[(String, String)]) -> Vec<FmRow> {
    let row =
        |(l, v): &(String, String)| FmRow { size: size_of::<FmRow>(), label: FmStr::new(l), value: FmStr::new(v) };
    rows.iter().map(row).collect()
}

fn doc_line(style: LineStyle, spans: &[FmDocSpan], image: &abi::FmImage) -> FmDocLine {
    let (style, level) = match style {
        LineStyle::Body => (abi::LINE_BODY, 0),
        LineStyle::Mono => (abi::LINE_MONO, 0),
        LineStyle::Heading(l) => (abi::LINE_HEADING, u32::from(l)),
        LineStyle::Bullet(l) => (abi::LINE_BULLET, u32::from(l)),
        LineStyle::Quote => (abi::LINE_QUOTE, 0),
        LineStyle::Code => (abi::LINE_CODE, 0),
        LineStyle::Image if !image.rgba.is_null() => (abi::LINE_IMAGE, 0),
        LineStyle::Image => (abi::LINE_BODY, 0),
    };
    let image = if style == abi::LINE_IMAGE { std::ptr::from_ref(image) } else { std::ptr::null() };
    FmDocLine { size: size_of::<FmDocLine>(), style, level, spans: spans.as_ptr(), span_count: spans.len(), image }
}

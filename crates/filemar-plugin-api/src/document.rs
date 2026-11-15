//! Documents in the Rust SDK: the styled lines a preview or a file's tab shows ([`Document`]), and their ABI form.

use crate::abi::{self, FmDocLine, FmDocSpan, FmRow, FmStr};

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

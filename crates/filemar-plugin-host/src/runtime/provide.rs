//! Asking a plugin's provider ([`filemar_plugin_api::abi::FmPluginApi::provide`]) and copying its answer, checked
//! against the limits filemar draws within.

use super::worker::Running;
use crate::protocol::{self, DocImage, DocLine, LogLevel, ProvideRequest, Provided};
use filemar_plugin_api::abi::{
    self, DATA_DOCUMENT, DATA_IMAGE, DATA_ROWS, FmProvideRequest, FmProvided, FmStr, FmStrList, IMAGE_MAX_SIZE,
    LINE_CODE, SPAN_COMMENT, TEXT_EDITABLE, TEXT_MAX_BYTES,
};
use std::ffi::c_void;

/// Most lines of a provided document.
const MAX_LINES: usize = 20_000;
/// Most rows of a Properties section.
const MAX_ROWS: usize = 200;
/// Most items of a virtual folder.
const MAX_ITEMS: usize = 1_000_000;

/// Runs the provider; `None` when it handed over nothing, failed or broke the limits (logged).
pub(super) fn ask(running: &Running, request: &ProvideRequest) -> Option<Provided> {
    let provide = running.api.provide?;
    let paths: Vec<FmStr> = request.paths.iter().map(|p| FmStr::new(p)).collect();
    let raw = FmProvideRequest {
        size: size_of::<FmProvideRequest>(),
        provider: FmStr::new(&request.provider),
        kind: request.kind,
        path: FmStr::new(&request.path),
        extension: FmStr::new(&request.extension),
        pixels: request.pixels,
        paths: FmStrList::new(&paths),
        argument: FmStr::new(&request.argument),
        reason: request.reason,
        text: FmStr::new(&request.text),
    };
    let mut out: Result<Option<Provided>, String> = Ok(None);
    // SAFETY: a live plugin table; `raw` and its strings live for the call; `out` is what `sink` writes to and
    // outlives the call; only this thread calls the plugin.
    unsafe { provide(running.api.plugin, &raw, (&raw mut out).cast(), sink) };
    out.and_then(|data| match &data {
        // The writer would refuse it too, but only here the log can name the provider.
        Some(provided) if wire_size(provided) > MAX_ANSWER => {
            Err(format!("the answer is larger than {} MB", protocol::MAX_FRAME >> 20))
        }
        _ => Ok(data),
    })
    .unwrap_or_else(|e| {
        running.context.log(LogLevel::Error, format!("provider {}: {e}", request.provider));
        None
    })
}

/// Largest answer sent: a frame minus room for the message around it.
const MAX_ANSWER: usize = protocol::MAX_FRAME as usize - (64 << 10);

/// The bytes `p` takes in a message, a little more rather than less (a length prefix counts 5 bytes).
fn wire_size(p: &Provided) -> usize {
    let strings = |list: &[String]| list.iter().map(|s| s.len() + 5).sum::<usize>();
    match p {
        Provided::Image { rgba, .. } => rgba.len() + 16,
        Provided::Document { lines, caption, .. } => {
            let spans = |l: &DocLine| l.spans.iter().map(|(text, _)| text.len() + 10).sum::<usize>();
            lines.iter().map(|l| spans(l) + 15).sum::<usize>() + caption.len() + 5
        }
        Provided::Rows(rows) => rows.iter().map(|(label, value)| label.len() + value.len() + 10).sum(),
        Provided::Items { paths, status, selected } => strings(paths) + strings(selected) + status.len() + 15,
        Provided::Text { text, caption, .. } => text.len() + caption.len() + 15,
        Provided::Saved => 5,
        Provided::Error(reason) => reason.len() + 10,
    }
}

unsafe extern "C" fn sink(user: *mut c_void, data: *const FmProvided) {
    // SAFETY: `user` is `ask`'s `out`; `data` is valid for this call (ABI contract).
    unsafe { *user.cast::<Result<Option<Provided>, String>>() = copy(data) };
}

/// # Safety
/// `data` must be null or a valid answer, everything it points to readable for the call.
pub(crate) unsafe fn copy(data: *const FmProvided) -> Result<Option<Provided>, String> {
    // SAFETY: guaranteed by the caller; `read` checks the size.
    let d = unsafe { super::host_api::read(data) }.map_err(|_| "malformed answer".to_owned())?;
    let text = |s: FmStr| -> Result<String, String> {
        // SAFETY: as above.
        unsafe { s.as_str() }.map(str::to_owned).map_err(|_| "text is not UTF-8".to_owned())
    };
    match d.kind {
        DATA_IMAGE => {
            // SAFETY: as above.
            let rgba = unsafe { copy_image(d.width, d.height, d.rgba) }?;
            Ok(Some(Provided::Image { width: d.width, height: d.height, rgba }))
        }
        DATA_DOCUMENT => {
            // SAFETY: as above.
            let lines = unsafe { copy_lines(d.lines, d.line_count) }?;
            Ok(Some(Provided::Document { lines, wrap: d.wrap != 0, caption: text(d.caption)? }))
        }
        // SAFETY: as above.
        DATA_ROWS => Ok(Some(Provided::Rows(unsafe { copy_rows(d.rows, d.row_count) }?))),
        abi::DATA_ITEMS => {
            if d.items.len > MAX_ITEMS || d.selected.len > MAX_ITEMS {
                return Err(format!("more than {MAX_ITEMS} items"));
            }
            // SAFETY: `len` strings each (ABI contract).
            let (items, selected) = unsafe { (d.items.as_slice(), d.selected.as_slice()) };
            let paths = items.iter().map(|&p| text(p)).collect::<Result<_, String>>()?;
            let selected = selected.iter().map(|&p| text(p)).collect::<Result<_, String>>()?;
            Ok(Some(Provided::Items { paths, status: text(d.caption)?, selected }))
        }
        abi::DATA_TEXT => {
            let (editable, caption) = (d.flags & TEXT_EDITABLE != 0, text(d.caption)?);
            // SAFETY: as above.
            Ok(Some(Provided::Text { text: unsafe { copy_text(d.text) }?, editable, caption }))
        }
        abi::DATA_SAVED => Ok(Some(Provided::Saved)),
        abi::DATA_ERROR => Ok(Some(Provided::Error(text(d.caption)?))),
        abi::DATA_NONE => Ok(None),
        other => Err(format!("unknown kind {other}")),
    }
}

/// # Safety
/// `s` must be readable for the call.
unsafe fn string(s: FmStr) -> Result<String, String> {
    // SAFETY: forwarded.
    unsafe { s.as_str() }.map(str::to_owned).map_err(|_| "text is not UTF-8".to_owned())
}

/// The pixels of an image of `width` × `height`, within the size filemar draws.
///
/// # Safety
/// `rgba` must be null or point to `width * height * 4` readable bytes.
pub(crate) unsafe fn copy_image(width: u32, height: u32, rgba: *const u8) -> Result<Vec<u8>, String> {
    let sizes = 1..=IMAGE_MAX_SIZE;
    if !sizes.contains(&width) || !sizes.contains(&height) || rgba.is_null() {
        return Err(format!("image of {width} × {height} pixels"));
    }
    // SAFETY: `width * height * 4` readable bytes (caller).
    Ok(unsafe { std::slice::from_raw_parts(rgba, width as usize * height as usize * 4) }.to_vec())
}

/// The lines of a document, their styles and levels within what filemar knows.
///
/// # Safety
/// `lines` must be null or point to `count` lines readable for the call, their spans as well.
pub(crate) unsafe fn copy_lines(lines: *const abi::FmDocLine, count: usize) -> Result<Vec<DocLine>, String> {
    if count > MAX_LINES {
        return Err(format!("more than {MAX_LINES} lines"));
    }
    let malformed = || "malformed answer".to_owned();
    // SAFETY: `count` lines (caller).
    let lines = unsafe { abi::elements(lines, count) }.ok_or_else(malformed)?;
    // Bytes of pixels the document's pictures hold so far.
    let mut pixels = 0;
    lines
        .map(|l| {
            // SAFETY: `span_count` spans (caller).
            let spans = unsafe { abi::elements(l.spans, l.span_count) }.ok_or_else(malformed)?;
            let spans = spans
                // SAFETY: a span's text is readable for the call (caller).
                .map(|s| Ok((unsafe { string(s.text) }?.replace(['\n', '\r'], " "), s.style.min(SPAN_COMMENT))))
                .collect::<Result<_, String>>()?;
            // A picture; a line that says it is one and has none is body text.
            let image = match l.style == abi::LINE_IMAGE && !l.image.is_null() {
                // SAFETY: the line's image is readable for the call, its pixels as well (caller).
                true => Some(unsafe {
                    let i = abi::read_struct(l.image).ok_or_else(malformed)?;
                    DocImage { width: i.width, height: i.height, rgba: copy_image(i.width, i.height, i.rgba)?.into() }
                }),
                false => None,
            };
            pixels += image.as_ref().map_or(0, |i| i.rgba.0.len());
            if pixels > abi::DOC_IMAGES_MAX_BYTES {
                return Err(format!(
                    "the pictures of a document hold more than {} MB",
                    abi::DOC_IMAGES_MAX_BYTES >> 20
                ));
            }
            let style = match l.style {
                abi::LINE_IMAGE if image.is_some() => abi::LINE_IMAGE,
                abi::LINE_IMAGE => abi::LINE_BODY,
                other => other.min(LINE_CODE),
            };
            Ok(DocLine { style, level: l.level.min(8), spans, image })
        })
        .collect()
}

/// The first [`MAX_ROWS`] label / value rows.
///
/// # Safety
/// `rows` must be null or point to `count` rows readable for the call.
pub(crate) unsafe fn copy_rows(rows: *const abi::FmRow, count: usize) -> Result<Vec<(String, String)>, String> {
    // SAFETY: `count` rows (caller).
    let rows = unsafe { abi::elements(rows, count.min(MAX_ROWS)) }.ok_or("malformed answer")?;
    // SAFETY: a row's strings are readable for the call (caller).
    rows.map(|r| unsafe { Ok((string(r.label)?, string(r.value)?)) }).collect()
}

/// A file's text, within the largest a tab shows.
///
/// # Safety
/// `text` must be readable for the call.
pub(crate) unsafe fn copy_text(text: FmStr) -> Result<String, String> {
    if text.len > TEXT_MAX_BYTES {
        return Err(format!("a text of more than {} MB", TEXT_MAX_BYTES >> 20));
    }
    // SAFETY: forwarded.
    unsafe { string(text) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_size_is_not_less_than_the_encoded_size() {
        let long = "/home/user/".repeat(300);
        let answers = [
            Provided::Image { width: 64, height: 64, rgba: vec![7; 64 * 64 * 4] },
            Provided::Document {
                lines: vec![
                    DocLine { style: 1, level: 2, spans: vec![(long.clone(), 3), ("x".into(), 1)], image: None };
                    50
                ],
                wrap: true,
                caption: "c".into(),
            },
            Provided::Rows(vec![(long.clone(), "v".into()); 20]),
            Provided::Items { paths: vec![long.clone(); 1000], status: "s".into(), selected: vec![long.clone(); 3] },
            Provided::Text { text: long.repeat(40), editable: true, caption: "UTF-8".into() },
            Provided::Saved,
            Provided::Error(long),
        ];
        for answer in &answers {
            let encoded = postcard::to_allocvec(answer).unwrap().len();
            assert!(wire_size(answer) >= encoded, "{answer:?}: {} < {encoded}", wire_size(answer));
        }
    }

    #[test]
    fn a_picture_of_a_document_is_copied_with_its_caption_and_one_without_pixels_is_body_text() {
        let pixels = [7u8; 8];
        let image = abi::FmImage { size: size_of::<abi::FmImage>(), width: 2, height: 1, rgba: pixels.as_ptr() };
        let span = abi::FmDocSpan { size: size_of::<abi::FmDocSpan>(), text: FmStr::new("cap"), style: 0 };
        let line = abi::FmDocLine {
            size: size_of::<abi::FmDocLine>(),
            style: abi::LINE_IMAGE,
            level: 0,
            spans: &span,
            span_count: 1,
            image: &image,
        };
        // SAFETY: the line and what it points to live for the test.
        let lines = unsafe { copy_lines(&line, 1) }.unwrap();
        let copied = lines[0].image.as_ref().map(|i| (i.width, i.height, i.rgba.0.len()));
        assert_eq!((lines[0].style, copied, lines[0].spans[0].0.as_str()), (abi::LINE_IMAGE, Some((2, 1, 8)), "cap"));
        let empty = abi::FmDocLine { image: std::ptr::null(), ..line };
        // SAFETY: as above.
        let lines = unsafe { copy_lines(&empty, 1) }.unwrap();
        assert_eq!((lines[0].style, lines[0].image.is_none()), (abi::LINE_BODY, true));
        let huge = abi::FmImage { width: IMAGE_MAX_SIZE + 1, ..image };
        // SAFETY: as above; the pixels are not read for a size that is refused.
        assert!(unsafe { copy_lines(&abi::FmDocLine { image: &huge, ..line }, 1) }.is_err());
    }
}

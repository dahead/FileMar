//! Copying what a plugin hands over in its answers – images, documents, rows, texts –, checked against the limits
//! filemar draws within.

use crate::protocol::{DocImage, DocLine};
use filemar_plugin_api::abi::{self, FmStr, IMAGE_MAX_SIZE, LINE_CODE, SPAN_COMMENT, TEXT_MAX_BYTES};

/// Most lines of a document.
const MAX_LINES: usize = 20_000;
/// Most rows of a Properties section.
const MAX_ROWS: usize = 200;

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

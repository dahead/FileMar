//! API 0.9: the answer functions for requests about files – an image, a document, rows and a text –, copied out
//! of the plugin's memory within the limits filemar draws in.

use super::context;
use crate::protocol::{Answer, Text};
use crate::runtime::provide::{copy_image, copy_lines, copy_rows, copy_text};
use filemar_plugin_api::abi::{self, FmDocument, FmImage, FmRow, FmStatus, FmText};
use std::ffi::c_void;

pub(super) unsafe extern "C" fn answer_image(host: *mut c_void, job: u64, image: *const FmImage) -> FmStatus {
    // SAFETY: our pointer and an image valid for the call (ABI contract).
    let ctx = unsafe { context(host) };
    ctx.copied_answer(job, true, || {
        // SAFETY: as above; `read_struct` checks the size.
        let i = unsafe { abi::read_struct(image) }.ok_or("malformed image")?;
        // SAFETY: `width * height * 4` readable bytes (ABI contract).
        let rgba = unsafe { copy_image(i.width, i.height, i.rgba) }?;
        Ok(Answer::Image { width: i.width, height: i.height, rgba: rgba.into() })
    })
}

pub(super) unsafe extern "C" fn answer_document(host: *mut c_void, job: u64, document: *const FmDocument) -> FmStatus {
    // SAFETY: our pointer and a document valid for the call (ABI contract).
    let ctx = unsafe { context(host) };
    ctx.copied_answer(job, true, || {
        // SAFETY: as above; `read_struct` checks the size.
        let d = unsafe { abi::read_struct(document) }.ok_or("malformed document")?;
        // SAFETY: `line_count` lines and a borrowed string (ABI contract).
        let (lines, caption) = unsafe { (copy_lines(d.lines, d.line_count)?, d.caption.as_str()) };
        let caption = caption.map_err(|_| "text is not UTF-8")?.to_owned();
        Ok(Answer::Document { lines, wrap: d.wrap != 0, caption })
    })
}

pub(super) unsafe extern "C" fn answer_rows(host: *mut c_void, job: u64, rows: *const FmRow, count: usize) -> FmStatus {
    // SAFETY: our pointer and `count` rows valid for the call (ABI contract).
    let ctx = unsafe { context(host) };
    // SAFETY: as above.
    ctx.copied_answer(job, true, || unsafe { copy_rows(rows, count) }.map(Answer::Rows))
}

pub(super) unsafe extern "C" fn answer_text(host: *mut c_void, job: u64, text: *const FmText) -> FmStatus {
    // SAFETY: our pointer and a text valid for the call (ABI contract).
    let ctx = unsafe { context(host) };
    ctx.copied_answer(job, true, || {
        // SAFETY: as above; `read_struct` checks the size.
        let t = unsafe { abi::read_struct(text) }.ok_or("malformed text")?;
        // SAFETY: borrowed strings (ABI contract).
        let (text, caption) = unsafe { (copy_text(t.text)?, t.caption.as_str()) };
        let caption = caption.map_err(|_| "text is not UTF-8")?.to_owned();
        Ok(Answer::Text(Text { text, editable: t.editable != 0, caption }))
    })
}

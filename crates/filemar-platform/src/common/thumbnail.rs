//! Own thumbnails for image files, used when the system has none (Linux without a cached thumbnail, Windows
//! when the shell cannot create one), and the preview pane's pictures.
//!
//! Decoding holds the whole image in memory (a 24-megapixel photo is 72 MB), and several threads decode at once
//! (thumbnail workers, the preview). All decodes share one budget ([`DECODE_BUDGET`]): a decode waits until its
//! pixels fit next to the others, and an image that needs more than the whole budget is not decoded.

use crate::common::image_util::from_dynamic;
use crate::types::Image;
use filemar_fs::listing::Ext;
use std::io::BufReader;
use std::path::Path;
use std::sync::{Condvar, Mutex};

/// Files above this size are not decoded for a thumbnail (too slow).
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// Bytes of decoded pixels all decodes of the process may hold at once: 42 megapixels of RGB (most cameras'
/// photos), 32 of RGBA.
pub(crate) const DECODE_BUDGET: u64 = 128 * 1024 * 1024;
/// What a decoder may allocate beyond the pixels it reports (its own tables and buffers); also the hard limit
/// against files whose header promises less than the decoder then allocates.
const DECODER_SLACK: u64 = 16 * 1024 * 1024;

/// Whether the own decoder reads images of files with the extension `ext`.
pub fn decodes_image(ext: &Ext) -> bool {
    matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "jfif" | "gif" | "bmp" | "webp" | "ico" | "tif" | "tiff")
}

static GATE: Gate = Gate::new(DECODE_BUDGET);

/// Decodes an image file and scales it to at most `size` px on the longer side. The file is read once (the header
/// first, then the pixels), not copied into memory.
pub fn image_thumbnail(path: &Path, size: u32) -> Option<Image> {
    decode_file(path, size, &GATE)
}

fn decode_file(path: &Path, size: u32, gate: &Gate) -> Option<Image> {
    if !decodes_image(&Ext::of_path(path)?) {
        return None;
    }
    // A named pipe called `x.png` would block the worker until something writes to it.
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > MAX_FILE_BYTES {
        return None;
    }
    let mut reader = image::ImageReader::new(BufReader::new(file)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(gate.budget + DECODER_SLACK);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    // A photo taken upright lies on its side in the file and notes how to turn it.
    let orientation = image::ImageDecoder::orientation(&mut decoder).ok();
    let _permit = gate.enter(image::ImageDecoder::total_bytes(&decoder))?;
    let mut picture = image::DynamicImage::from_decoder(decoder).ok()?;
    if let Some(orientation) = orientation {
        picture.apply_orientation(orientation);
    }
    Some(from_dynamic(picture, size))
}

/// The shared decode budget: bytes of pixels held by running decodes. Waiting decodes go in turn (first come,
/// first served), so a large image is not starved by a stream of small ones.
struct Gate {
    budget: u64,
    state: Mutex<GateState>,
    changed: Condvar,
}

struct GateState {
    held: u64,
    next_ticket: u64,
    serving: u64,
}

/// Bytes taken from a [`Gate`] until dropped.
struct Permit<'a> {
    gate: &'a Gate,
    bytes: u64,
}

impl Gate {
    const fn new(budget: u64) -> Gate {
        Gate { budget, state: Mutex::new(GateState { held: 0, next_ticket: 0, serving: 0 }), changed: Condvar::new() }
    }

    /// Waits until `bytes` fit into the budget; `None` if they never can.
    fn enter(&self, bytes: u64) -> Option<Permit<'_>> {
        if bytes > self.budget {
            return None;
        }
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let ticket = state.next_ticket;
        state.next_ticket += 1;
        while state.serving != ticket || state.held + bytes > self.budget {
            state = self.changed.wait(state).unwrap_or_else(|e| e.into_inner());
        }
        state.held += bytes;
        state.serving += 1;
        self.changed.notify_all();
        Some(Permit { gate: self, bytes })
    }
}

impl Drop for Permit<'_> {
    fn drop(&mut self) {
        let mut state = self.gate.state.lock().unwrap_or_else(|e| e.into_inner());
        state.held -= self.bytes;
        self.gate.changed.notify_all();
    }
}

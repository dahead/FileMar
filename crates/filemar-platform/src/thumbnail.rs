//! Own thumbnails for image files, used when the system has none (Linux without a cached thumbnail, Windows
//! when the shell cannot create one), and the preview pane's pictures.
//!
//! Decoding holds the whole image in memory (a 24-megapixel photo is 72 MB), and several threads decode at once
//! (thumbnail workers, the preview). All decodes share one budget ([`DECODE_BUDGET`]): a decode waits until its
//! pixels fit next to the others, and an image that needs more than the whole budget is not decoded.

use crate::Image;
use crate::image_util::from_dynamic;
use std::io::BufReader;
use std::path::Path;
use std::sync::{Condvar, Mutex};

/// Files above this size are not decoded for a thumbnail (too slow).
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// Bytes of decoded pixels all decodes of the process may hold at once: 42 megapixels of RGB (most cameras'
/// photos), 32 of RGBA.
pub const DECODE_BUDGET: u64 = 128 * 1024 * 1024;
/// What a decoder may allocate beyond the pixels it reports (its own tables and buffers); also the hard limit
/// against files whose header promises less than the decoder then allocates.
const DECODER_SLACK: u64 = 16 * 1024 * 1024;

/// Extensions (lowercase) the own decoder handles.
pub const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "jfif", "gif", "bmp", "webp", "ico", "tif", "tiff"];

pub fn is_image_ext(ext: &str) -> bool {
    IMAGE_EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(ext))
}

static GATE: Gate = Gate::new(DECODE_BUDGET);

/// Decodes an image file and scales it to at most `size` px on the longer side. The file is read once (the header
/// first, then the pixels), not copied into memory.
pub fn image_thumbnail(path: &Path, size: u32) -> Option<Image> {
    decode_file(path, path.extension()?.to_str()?, size, &GATE)
}

/// [`image_thumbnail`] of a file whose name does not say what it is (a copy of something kept under another
/// name): `ext` is the extension it goes by.
pub fn image_thumbnail_as(path: &Path, ext: &str, size: u32) -> Option<Image> {
    decode_file(path, ext, size, &GATE)
}

fn decode_file(path: &Path, ext: &str, size: u32, gate: &Gate) -> Option<Image> {
    if !is_image_ext(ext) {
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
    let decoder = reader.into_decoder().ok()?;
    let _permit = gate.enter(image::ImageDecoder::total_bytes(&decoder))?;
    Some(from_dynamic(image::DynamicImage::from_decoder(decoder).ok()?, size))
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    #[test]
    fn a_named_pipe_gets_no_thumbnail_instead_of_blocking() {
        let dir = tempfile::tempdir().unwrap();
        let fifo = dir.path().join("pipe.png");
        // Only where `mkfifo` exists (not on Windows, which has no named pipes in folders).
        if !std::process::Command::new("mkfifo").arg(&fifo).status().is_ok_and(|s| s.success()) {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(image_thumbnail(&fifo, 64).is_none());
        });
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(true), "the thumbnail of a FIFO blocked");
    }

    #[test]
    fn thumbnail_of_png() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pic.png");
        image::RgbaImage::from_pixel(300, 150, image::Rgba([255, 0, 0, 255])).save(&file).unwrap();
        let thumb = image_thumbnail(&file, 64).unwrap();
        assert_eq!((thumb.width, thumb.height), (64, 32));
        assert_eq!(&thumb.rgba[..4], &[255, 0, 0, 255]);
    }

    #[test]
    fn no_thumbnail_for_other_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "text").unwrap();
        assert!(image_thumbnail(&file, 64).is_none());
        let broken = dir.path().join("broken.png");
        std::fs::write(&broken, "not a png").unwrap();
        assert!(image_thumbnail(&broken, 64).is_none());
    }

    #[test]
    fn an_image_larger_than_the_budget_is_not_decoded() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pic.png");
        image::RgbaImage::from_pixel(300, 150, image::Rgba([0, 0, 255, 255])).save(&file).unwrap();
        // 300 × 150 RGBA pixels are 180,000 bytes.
        assert!(decode_file(&file, "png", 64, &Gate::new(179_999)).is_none());
        assert!(decode_file(&file, "png", 64, &Gate::new(180_000)).is_some());
    }

    #[test]
    fn decodes_wait_until_their_pixels_fit_into_the_budget() {
        let gate = Gate::new(100);
        let first = gate.enter(60).unwrap();
        let entered = AtomicBool::new(false);
        std::thread::scope(|s| {
            s.spawn(|| {
                let _second = gate.enter(60).unwrap();
                entered.store(true, Ordering::SeqCst);
            });
            std::thread::sleep(Duration::from_millis(50));
            assert!(!entered.load(Ordering::SeqCst), "two decodes over the budget ran at once");
            drop(first);
        });
        assert!(entered.load(Ordering::SeqCst));
        assert_eq!(gate.state.lock().unwrap().held, 0);
    }
}

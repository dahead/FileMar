//! Reading a file for the preview, on a worker thread: images are decoded (or the system thumbnail is used),
//! text is read up to a limit and recognized as plain text, JSON (pretty-printed) or Markdown. Everything the UI
//! thread needs is prepared here: styled lines ([`TextDoc`]) and images in GPUI's BGRA format.

use super::format::{PreviewFormat, TextFormat};
use super::loaded::{Loaded, NoPreview, build};
use filemar_fs::path::{ItemLocation, LocalPath};
use filemar_platform::Image;
use filemar_ui_base::theme::metrics as m;
use gpui::RenderImage;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

/// Longer side of a decoded preview image (px).
const IMAGE_MAX: u32 = 2048;
/// Text previews show at most this many lines.
const MAX_LINES: usize = 3000;

/// Loads the preview of the item at `at` (`None`: a virtual place), a folder or a file (blocking). `native`: a type
/// with a system preview handler is left to it (after images and known text types).
pub(super) fn load(at: Option<&ItemLocation>, folder: bool, native: bool) -> Loaded {
    match (at, folder) {
        (Some(ItemLocation::Local(path)), true) => super::formats::folder(path),
        (Some(ItemLocation::Local(path)), false) => load_file(path, native),
        // A server's folders are not read.
        (Some(ItemLocation::Remote(_)), true) => Loaded::Nothing(NoPreview::ServerFolder),
        // A server's file through a local copy (kept while the file stays the same).
        (Some(ItemLocation::Remote(remote)), false) => {
            match crate::remote_files::preview_copy(remote, crate::remote_files::PREVIEW_MAX) {
                Ok(Some(copy)) => load_file(&copy, native),
                Ok(None) => Loaded::Nothing(NoPreview::ServerFileTooLarge),
                Err(e) => Loaded::Nothing(NoPreview::ServerCopy(e)),
            }
        }
        // Inside an archive: no folder the system can read.
        (Some(ItemLocation::InArchive(_)) | None, true) => {
            Loaded::Nothing(NoPreview::FolderUnreadable(std::io::ErrorKind::NotFound.into()))
        }
        // Inside an archive: no file the system can read.
        (Some(ItemLocation::InArchive(_)) | None, false) => Loaded::Nothing(NoPreview::InArchive),
    }
}

/// [`load`] for a file on this computer.
fn load_file(path: &LocalPath, native: bool) -> Loaded {
    let platform = filemar_platform::current();
    // A named pipe or a device would block every reader (thumbnailers too) until something writes.
    match std::fs::metadata(path) {
        Ok(meta) if !meta.is_file() => {
            return Loaded::Nothing(NoPreview::NotAFile);
        }
        Err(e) => return Loaded::Nothing(NoPreview::Unreadable(e)),
        Ok(_) => {}
    }
    let name = path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
    let format = PreviewFormat::of_name(&name);
    match format {
        PreviewFormat::Archive(archive) => return super::formats::archive(path, archive),
        PreviewFormat::Image => {
            let original = image_dimensions(path);
            if let Some(image) = filemar_platform::image_thumbnail(path, IMAGE_MAX) {
                return image_loaded(image, original);
            }
        }
        PreviewFormat::Table(_) | PreviewFormat::Text(_) | PreviewFormat::Other => {}
    }
    if native && !format.is_known_text() && platform.previews().is_some_and(|p| p.has_preview_handler(path)) {
        return Loaded::Native(path.clone());
    }
    match read_text(path, m::PREVIEW_MAX_TEXT) {
        Ok(Some((text, truncated))) => match format {
            PreviewFormat::Table(separator) => super::formats::table(&text, separator, truncated),
            PreviewFormat::Text(kind) => text_loaded(text, kind, truncated),
            PreviewFormat::Image | PreviewFormat::Archive(_) | PreviewFormat::Other if text.is_empty() => {
                thumbnail_or_hex(path)
            }
            PreviewFormat::Image | PreviewFormat::Archive(_) | PreviewFormat::Other => {
                text_loaded(text, TextFormat::Plain, truncated)
            }
        },
        Ok(None) => thumbnail_or_hex(path),
        Err(e) => Loaded::Nothing(NoPreview::Unreadable(e)),
    }
}

/// `text` (read up to the limit; `truncated` when there is more) styled as `kind`.
fn text_loaded(text: String, kind: TextFormat, truncated: bool) -> Loaded {
    let text = if kind == TextFormat::Json && !truncated { pretty_json(&text).unwrap_or(text) } else { text };
    let (text, cut) = limit_lines(text);
    Loaded::Text { doc: build(&text, kind.into()), truncated: truncated || cut, caption: None }
}

/// A file that is no text: the system's thumbnail (PDF, Office, video), else a hex dump.
fn thumbnail_or_hex(path: &LocalPath) -> Loaded {
    match filemar_platform::current().icons().thumbnail(path, 512) {
        Some(image) => image_loaded(image, None),
        None => super::formats::hex(path),
    }
}

/// A decoded image as GPUI draws it (BGRA), converted here so the UI thread only uploads it.
fn image_loaded(image: Image, original: Option<(u32, u32)>) -> Loaded {
    let Image { width, height, mut rgba } = image;
    for px in rgba.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    let Some(buffer) = image::RgbaImage::from_raw(width, height, rgba) else {
        return Loaded::Nothing(NoPreview::NotShowable);
    };
    let frame = image::Frame::new(buffer);
    let image = Arc::new(RenderImage::new(smallvec::smallvec![frame]));
    Loaded::Image { image, size: (width, height), original }
}

/// Size of an image without decoding it.
fn image_dimensions(path: &Path) -> Option<(u32, u32)> {
    image_size::size(path)
}

/// The first `max` bytes as text; `None` for binary content (NUL bytes or invalid UTF-8 that is not Latin-1-like).
fn read_text(path: &Path, max: usize) -> std::io::Result<Option<(String, bool)>> {
    let file = std::fs::File::open(path)?;
    let len = file.metadata()?.len();
    let mut bytes = Vec::with_capacity((len as usize).min(max));
    file.take(max as u64).read_to_end(&mut bytes)?;
    let truncated = len > bytes.len() as u64;
    if bytes.iter().take(8192).any(|&b| b == 0) {
        return Ok(None);
    }
    let text = match String::from_utf8(bytes) {
        Ok(t) => t,
        Err(e) => {
            let bytes = e.into_bytes();
            // A cut in the middle of a multi-byte character at the end is fine; other errors mean "not UTF-8".
            match std::str::from_utf8(&bytes) {
                Err(err) if err.valid_up_to() + 4 >= bytes.len() && truncated => {
                    String::from_utf8_lossy(&bytes[..err.valid_up_to()]).into_owned()
                }
                _ => bytes.iter().map(|&b| b as char).collect(),
            }
        }
    };
    Ok(Some((text.trim_start_matches('\u{feff}').to_owned(), truncated)))
}

fn pretty_json(text: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    serde_json::to_string_pretty(&value).ok()
}

fn limit_lines(text: String) -> (String, bool) {
    match text.match_indices('\n').nth(MAX_LINES) {
        Some((pos, _)) => (text[..pos].to_owned(), true),
        None => (text, false),
    }
}

/// Reading image headers without the `imagesize` crate: PNG, GIF, BMP and JPEG are enough for the caption.
mod image_size {
    use std::io::Read;
    use std::path::Path;

    pub(super) fn size(path: &Path) -> Option<(u32, u32)> {
        let mut head = [0u8; 64 * 1024];
        let mut file = std::fs::File::open(path).ok()?;
        let n = file.read(&mut head).ok()?;
        let h = &head[..n];
        let be32 = |o: usize| h.get(o..o + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
        let le16 = |o: usize| h.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as u32);
        let le32 = |o: usize| h.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        if h.starts_with(b"\x89PNG") {
            return Some((be32(16)?, be32(20)?));
        }
        if h.starts_with(b"GIF8") {
            return Some((le16(6)?, le16(8)?));
        }
        if h.starts_with(b"BM") {
            return Some((le32(18)?, (le32(22)? as i32).unsigned_abs()));
        }
        if h.starts_with(&[0xFF, 0xD8]) {
            let mut i = 2;
            while i + 9 < h.len() {
                if h[i] != 0xFF {
                    return None;
                }
                let marker = h[i + 1];
                let len = u16::from_be_bytes([h[i + 2], h[i + 3]]) as usize;
                if (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
                    let height = u16::from_be_bytes([h[i + 5], h[i + 6]]) as u32;
                    let width = u16::from_be_bytes([h[i + 7], h[i + 8]]) as u32;
                    return Some((width, height));
                }
                i += 2 + len;
            }
        }
        None
    }
}

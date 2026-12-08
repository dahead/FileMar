//! Reading a file for the preview, on a worker thread: images are decoded (or the system thumbnail is used),
//! text is read up to a limit and recognized as plain text, JSON (pretty-printed) or Markdown. Everything the UI
//! thread needs is prepared here: styled lines ([`TextDoc`]) and images in GPUI's BGRA format.

use super::format::{PreviewFormat, TextFormat};
use super::loaded::{Loaded, NoPreview, build};
use filemar_fs::listing::ItemKind;
use filemar_fs::path::{ItemLocation, LocalPath};
use filemar_fs::usage::Dimensions;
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

/// Who shows a file of a type the system has a preview handler for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PreviewSource {
    /// The system's preview handler, in a native window (after images and known text types, which filemar shows).
    System,
    /// filemar itself: text, a thumbnail or a hex dump.
    Own,
}

impl PreviewSource {
    /// The system's preview handlers when `on` (the setting), else filemar's own previews.
    pub(crate) fn system_if(on: bool) -> PreviewSource {
        if on { PreviewSource::System } else { PreviewSource::Own }
    }
}

/// Text read for a preview, up to a limit.
struct TextRead {
    text: String,
    /// The file has more than was read or is shown.
    truncated: bool,
}

impl TextRead {
    /// At most [`MAX_LINES`] lines of it.
    fn limit_lines(self) -> TextRead {
        match self.text.match_indices('\n').nth(MAX_LINES) {
            Some((pos, _)) => TextRead { text: self.text[..pos].to_owned(), truncated: true },
            None => self,
        }
    }
}

/// Loads the preview of the item at `at` (`None`: a virtual place) of `kind` (blocking); `source` says who shows
/// the types the system has a preview handler for.
pub(super) fn load(at: Option<&ItemLocation>, kind: ItemKind, source: PreviewSource) -> Loaded {
    match (at, kind.is_folder()) {
        (Some(ItemLocation::Local(path)), true) => super::formats::folder(path),
        (Some(ItemLocation::Local(path)), false) => load_file(path, source),
        // A server's folders are not read.
        (Some(ItemLocation::Remote(_)), true) => Loaded::Nothing(NoPreview::ServerFolder),
        // A server's file through a local copy (kept while the file stays the same).
        (Some(ItemLocation::Remote(remote)), false) => {
            match crate::remote_files::preview_copy(remote, crate::remote_files::PREVIEW_MAX) {
                Ok(Some(copy)) => load_file(&copy, source),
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
fn load_file(path: &LocalPath, source: PreviewSource) -> Loaded {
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
    let handled = || platform.previews().is_some_and(|p| p.has_preview_handler(path));
    match source {
        PreviewSource::System if !format.is_known_text() && handled() => return Loaded::Native(path.clone()),
        PreviewSource::System | PreviewSource::Own => {}
    }
    match read_text(path, m::PREVIEW_MAX_TEXT) {
        Ok(Some(read)) => match format {
            PreviewFormat::Table(separator) => super::formats::table(&read.text, separator, read.truncated),
            PreviewFormat::Text(kind) => text_loaded(read, kind),
            PreviewFormat::Image | PreviewFormat::Archive(_) | PreviewFormat::Other if read.text.is_empty() => {
                thumbnail_or_hex(path)
            }
            PreviewFormat::Image | PreviewFormat::Archive(_) | PreviewFormat::Other => {
                text_loaded(read, TextFormat::Plain)
            }
        },
        Ok(None) => thumbnail_or_hex(path),
        Err(e) => Loaded::Nothing(NoPreview::Unreadable(e)),
    }
}

/// The text read, styled as `kind`.
fn text_loaded(read: TextRead, kind: TextFormat) -> Loaded {
    let read = match pretty_json(&read.text) {
        Some(pretty) if kind == TextFormat::Json && !read.truncated => TextRead { text: pretty, truncated: false },
        _ => read,
    };
    let TextRead { text, truncated } = read.limit_lines();
    Loaded::Text { doc: build(&text, kind.into()), truncated, caption: None }
}

/// A file that is no text: the system's thumbnail (PDF, Office, video), else a hex dump.
fn thumbnail_or_hex(path: &LocalPath) -> Loaded {
    match filemar_platform::current().icons().thumbnail(path, 512) {
        Some(image) => image_loaded(image, None),
        None => super::formats::hex(path),
    }
}

/// A decoded image as GPUI draws it (BGRA), converted here so the UI thread only uploads it.
fn image_loaded(image: Image, original: Option<Dimensions>) -> Loaded {
    let Image { width, height, mut rgba } = image;
    for px in rgba.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    let Some(buffer) = image::RgbaImage::from_raw(width, height, rgba) else {
        return Loaded::Nothing(NoPreview::NotShowable);
    };
    let frame = image::Frame::new(buffer);
    let image = Arc::new(RenderImage::new(smallvec::smallvec![frame]));
    Loaded::Image { image, size: Dimensions { width, height }, original }
}

/// Size of an image without decoding it.
fn image_dimensions(path: &Path) -> Option<Dimensions> {
    image_size::size(path)
}

/// The first `max` bytes as text; `None` for binary content (NUL bytes or invalid UTF-8 that is not Latin-1-like).
fn read_text(path: &Path, max: usize) -> std::io::Result<Option<TextRead>> {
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
    Ok(Some(TextRead { text: text.trim_start_matches('\u{feff}').to_owned(), truncated }))
}

fn pretty_json(text: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    serde_json::to_string_pretty(&value).ok()
}

/// Reading image headers without the `imagesize` crate: PNG, GIF, BMP and JPEG are enough for the caption.
mod image_size {
    use filemar_fs::usage::Dimensions;
    use std::io::Read;
    use std::path::Path;

    pub(super) fn size(path: &Path) -> Option<Dimensions> {
        let mut head = [0u8; 64 * 1024];
        let mut file = std::fs::File::open(path).ok()?;
        let n = file.read(&mut head).ok()?;
        let h = &head[..n];
        let be32 = |o: usize| h.get(o..o + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
        let le16 = |o: usize| h.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as u32);
        let le32 = |o: usize| h.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        if h.starts_with(b"\x89PNG") {
            return Some(Dimensions { width: be32(16)?, height: be32(20)? });
        }
        if h.starts_with(b"GIF8") {
            return Some(Dimensions { width: le16(6)?, height: le16(8)? });
        }
        if h.starts_with(b"BM") {
            return Some(Dimensions { width: le32(18)?, height: (le32(22)? as i32).unsigned_abs() });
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
                    return Some(Dimensions { width, height });
                }
                i += 2 + len;
            }
        }
        None
    }
}

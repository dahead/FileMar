//! Reading a file for the preview, on a worker thread: images are decoded (or the system thumbnail is used),
//! text is read up to a limit and recognized as plain text, JSON (pretty-printed) or Markdown. Everything the UI
//! thread needs is prepared here: styled lines ([`TextDoc`]) and images in GPUI's BGRA format.

use super::doc::{self, TextDoc};
use crate::theme::metrics as m;
use filemar_platform::{Image, Platform};
use gpui::RenderImage;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

/// Longer side of a decoded preview image (px).
const IMAGE_MAX: u32 = 2048;
/// Text previews show at most this many lines.
const MAX_LINES: usize = 3000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Syntax {
    Plain,
    Json,
    Markdown,
    /// Source code with this comment style.
    Code(super::highlight::CommentStyle),
    /// Folder or archive contents (folders highlighted).
    Listing,
    /// An aligned table (the first line is the header).
    Table,
    Hex,
}

pub enum Loaded {
    Text {
        doc: TextDoc,
        truncated: bool,
        /// Shown under the name (e.g. "3 folders, 12 files").
        caption: Option<String>,
    },
    Image {
        image: Arc<RenderImage>,
        /// Size of the decoded image (px).
        size: (u32, u32),
        /// Size of the file's image when it was scaled down for the preview.
        original: Option<(u32, u32)>,
    },
    /// Nothing to show; the text says why.
    Message(String),
    /// The system's preview handler shows it (quick look on Windows, [`filemar_platform::preview_host`]).
    Native,
}

const TEXT_EXTENSIONS: &[&str] = &[
    "txt",
    "log",
    "md",
    "markdown",
    "json",
    "jsonc",
    "toml",
    "yaml",
    "yml",
    "ini",
    "cfg",
    "conf",
    "xml",
    "html",
    "htm",
    "css",
    "js",
    "ts",
    "tsx",
    "jsx",
    "rs",
    "c",
    "h",
    "cpp",
    "hpp",
    "cs",
    "java",
    "kt",
    "go",
    "py",
    "rb",
    "php",
    "sh",
    "bash",
    "zsh",
    "fish",
    "ps1",
    "psm1",
    "bat",
    "cmd",
    "sql",
    "csv",
    "tsv",
    "lua",
    "swift",
    "gradle",
    "properties",
    "env",
    "gitignore",
    "gitattributes",
    "editorconfig",
    "lock",
    "svg",
    "desktop",
    "service",
    "srt",
];

fn syntax_of(ext: &str) -> Syntax {
    match ext {
        "json" | "jsonc" => Syntax::Json,
        "md" | "markdown" => Syntax::Markdown,
        _ => super::highlight::style_of(ext).map_or(Syntax::Plain, Syntax::Code),
    }
}

/// Loads the preview of `path` (blocking). `native`: a type with a system preview handler is left to it (after
/// images and known text types, like FileMan's quick look).
pub fn load(platform: &dyn Platform, path: &Path, is_dir: bool, native: bool) -> Loaded {
    if filemar_core::remote::is_remote(path) {
        // A server's file through a local copy (kept while the file stays the same); its folders are not read.
        if is_dir {
            return Loaded::Message(filemar_core::i18n::t("preview.server_folder").into());
        }
        return match crate::remote_files::preview_copy(path, crate::remote_files::PREVIEW_MAX) {
            Ok(Some(copy)) => load(platform, &copy, false, native),
            Ok(None) => Loaded::Message(filemar_core::i18n::t("preview.server_file_too_large").into()),
            Err(e) => Loaded::Message(filemar_core::tf!("common.cannot_read_file", e)),
        };
    }
    if !is_dir {
        // A named pipe or a device would block every reader (thumbnailers too) until something writes.
        match std::fs::metadata(path) {
            Ok(meta) if !meta.is_file() => {
                return Loaded::Message(filemar_core::i18n::t("common.not_regular_file").into());
            }
            Err(e) => return Loaded::Message(filemar_core::tf!("common.cannot_read_file", e)),
            Ok(_) => {}
        }
    }
    if is_dir {
        return super::formats::folder(platform, path);
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if ext == "zip" {
        return super::formats::zip(path);
    }
    if filemar_platform::thumbnail::is_image_ext(&ext) {
        let original = image_dimensions(path);
        if let Some(image) = filemar_platform::thumbnail::image_thumbnail(path, IMAGE_MAX) {
            return image_loaded(image, original);
        }
    }
    let known_text = TEXT_EXTENSIONS.contains(&ext.as_str()) || ext.is_empty();
    if native && !known_text && platform.has_preview_handler(path) {
        return Loaded::Native;
    }
    match read_text(path, m::PREVIEW_MAX_TEXT) {
        Ok(Some((text, truncated))) if matches!(ext.as_str(), "csv" | "tsv") => {
            super::formats::table(&text, if ext == "tsv" { '\t' } else { ',' }, truncated)
        }
        Ok(Some((text, truncated))) if known_text || !text.is_empty() => {
            let syntax = syntax_of(&ext);
            let text = if syntax == Syntax::Json && !truncated { pretty_json(&text).unwrap_or(text) } else { text };
            let (text, cut) = limit_lines(text);
            Loaded::Text { doc: build(&text, syntax), truncated: truncated || cut, caption: None }
        }
        Ok(_) => match platform.thumbnail(path, 512) {
            // Documents with a system thumbnail (PDF, Office, video).
            Some(image) => image_loaded(image, None),
            None => super::formats::hex(path),
        },
        Err(e) => Loaded::Message(filemar_core::tf!("common.cannot_read_file", e)),
    }
}

/// Styled lines for `text`.
pub fn build(text: &str, syntax: Syntax) -> TextDoc {
    match syntax {
        Syntax::Plain => doc::plain(text),
        Syntax::Json => doc::json(text),
        Syntax::Markdown => doc::markdown(text),
        Syntax::Code(style) => super::highlight::code(text, style),
        Syntax::Listing => doc::listing(text),
        Syntax::Table => doc::table(text),
        Syntax::Hex => doc::hex(text),
    }
}

/// A decoded image as GPUI draws it (BGRA), converted here so the UI thread only uploads it.
fn image_loaded(image: Image, original: Option<(u32, u32)>) -> Loaded {
    let Image { width, height, mut rgba } = image;
    for px in rgba.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    let Some(buffer) = image::RgbaImage::from_raw(width, height, rgba) else {
        return Loaded::Message(filemar_core::i18n::t("preview.no_preview_available").into());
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

    pub fn size(path: &Path) -> Option<(u32, u32)> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_named_pipe_gets_a_message_instead_of_blocking_the_worker() {
        let dir = tempfile::tempdir().unwrap();
        let fifo = dir.path().join("pipe.txt");
        // Only where `mkfifo` exists (not on Windows, which has no named pipes in folders).
        if !std::process::Command::new("mkfifo").arg(&fifo).status().is_ok_and(|s| s.success()) {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let loaded = load(filemar_platform::current(), &fifo, false, false);
            let _ = tx.send(matches!(loaded, Loaded::Message(_)));
        });
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(true), "the preview of a FIFO blocked");
    }
}

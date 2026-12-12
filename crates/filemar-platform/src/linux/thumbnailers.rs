//! The desktop's thumbnailers (freedesktop `*.thumbnailer` files: ffmpegthumbnailer for videos, glycin for images,
//! gsf-office, …) and writing their results into the shared thumbnail cache, so filemar, Nautilus, Dolphin and
//! the file pickers all use the same thumbnails (Thumbnail Managing Standard).

use super::bounded_child::kill_group;
use super::desktop_entry;
use super::mime::{MimeDb, MimeType};
use super::thumbnailer_sandbox as sandbox;
use super::xdg;
use crate::common::{ExecCode, ExecLine};
use crate::types::Image;
use std::borrow::Cow;
use std::collections::HashMap;
use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// A thumbnailer that runs longer than this is stopped (a broken or huge file must not block a worker).
const TIMEOUT: Duration = Duration::from_secs(15);
/// How often a running thumbnailer is checked on kernels without pidfd (before 5.3); otherwise its end wakes the
/// waiting worker at once.
const FALLBACK_POLL: Duration = Duration::from_millis(15);

/// The field codes of a thumbnailer's `Exec` value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ThumbCode {
    /// `%i`: the file's path.
    Input,
    /// `%u`: the file's URI.
    Uri,
    /// `%o`: the image to write.
    Output,
    /// `%s`: the size in pixels.
    Size,
}

impl ExecCode for ThumbCode {
    fn of(letter: char) -> Option<ThumbCode> {
        Some(match letter {
            'i' => ThumbCode::Input,
            'u' => ThumbCode::Uri,
            'o' => ThumbCode::Output,
            's' => ThumbCode::Size,
            _ => return None,
        })
    }
}

/// A thumbnailer program that can draw a decoration of its own onto the picture, and the option that asks for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Decorator {
    /// `ffmpegthumbnailer`: `-f` draws a film strip along the picture's left and right edge. Its thumbnailer file
    /// asks for it, and the strip's width follows the video's size, so it differs from picture to picture.
    FfmpegThumbnailer,
}

impl Decorator {
    /// The decorator `exec` runs, if its program is one.
    fn of(exec: &ExecLine<ThumbCode>) -> Option<Decorator> {
        let program = exec.program()?;
        match Path::new(program.as_ref()).file_name()?.to_str()? {
            "ffmpegthumbnailer" => Some(Decorator::FfmpegThumbnailer),
            _ => None,
        }
    }

    /// The option that asks for the decoration.
    fn option(self) -> &'static str {
        match self {
            Decorator::FfmpegThumbnailer => "-f",
        }
    }

    /// `exec` as it is run: without the decoration, so every picture is the plain frame of the video.
    fn plain(exec: ExecLine<ThumbCode>) -> ExecLine<ThumbCode> {
        match Decorator::of(&exec) {
            Some(decorator) => exec.without_args(|arg| arg.text().is_some_and(|text| text == decorator.option())),
            None => exec,
        }
    }
}

/// Thumbnailer command lines (`Exec=`) per MIME type.
struct Thumbnailers {
    by_mime: HashMap<MimeType, ExecLine<ThumbCode>>,
}

fn thumbnailers() -> &'static Thumbnailers {
    // Process-wide: the installed thumbnailers, read once for every thumbnail worker; bounded by what is installed.
    static ALL: OnceLock<Thumbnailers> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut by_mime = HashMap::new();
        // The user's own folder first: its entries win over the system's.
        let dirs = std::iter::once(xdg::data_home()).chain(xdg::data_dirs());
        for dir in dirs {
            let Ok(entries) = std::fs::read_dir(dir.join("thumbnailers")) else { continue };
            for entry in entries.flatten() {
                if entry.path().extension().is_some_and(|e| e == "thumbnailer")
                    && let Ok(text) = std::fs::read_to_string(entry.path())
                {
                    add_entry(&text, &mut by_mime);
                }
            }
        }
        Thumbnailers { by_mime }
    })
}

/// Adds the MIME types of one `.thumbnailer` file whose program is installed (types already known stay). Only the
/// `[Thumbnailer Entry]` group counts; keys may have spaces around `=`, and values have their string escapes undone.
fn add_entry(text: &str, by_mime: &mut HashMap<MimeType, ExecLine<ThumbCode>>) {
    let (mut exec, mut try_exec, mut types) = (None, None, None);
    let mut in_group = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_group = line == "[Thumbnailer Entry]";
            continue;
        }
        let Some((key, value)) = line.split_once('=').filter(|_| in_group) else { continue };
        let value = value.trim();
        match key.trim() {
            "Exec" => exec = Some(Decorator::plain(ExecLine::parse(&desktop_entry::unescape(value)))),
            "TryExec" => try_exec = Some(desktop_entry::unescape(value)),
            "MimeType" => types = Some(value),
            _ => {}
        }
    }
    let (Some(exec), Some(types)) = (exec, types) else { return };
    let program = try_exec.or_else(|| exec.program().map(Cow::into_owned)).unwrap_or_default();
    if !installed(&program) {
        return;
    }
    for mime in types.split(';').filter_map(MimeType::new) {
        by_mime.entry(mime).or_insert_with(|| exec.clone());
    }
}

pub(super) fn installed(program: &str) -> bool {
    if program.contains('/') {
        return Path::new(program).is_file();
    }
    std::env::var_os("PATH").is_some_and(|paths| std::env::split_paths(&paths).any(|d| d.join(program).is_file()))
}

/// Creates the thumbnail of `path` with the desktop's thumbnailer for its type and stores it in the shared cache
/// (`root`/<size folder>/<md5>.png). Returns the stored file, or `None` when there is no thumbnailer, it failed
/// or took too long (failures are remembered in `root`/fail/, as the standard asks).
pub(super) fn create(root: &Path, path: &Path, size: u32) -> Option<PathBuf> {
    // Never thumbnail the thumbnail cache itself.
    if path.starts_with(root) {
        return None;
    }
    let db = MimeDb::get();
    let name = path.file_name()?.to_string_lossy();
    let mime = db.type_for_name(&name);
    let all = thumbnailers();
    let exec = all.by_mime.get(mime).or_else(|| db.parents(mime).into_iter().find_map(|p| all.by_mime.get(p)))?;
    let meta = std::fs::metadata(path).ok()?;
    let mtime = super::thumb_cache::mtime_stamp(meta.modified().ok()?)?;
    let uri = xdg::file_uri(path);
    let file_name = super::thumb_cache::cache_name(path);
    let fail = root.join("fail").join(concat!("filemar-", env!("CARGO_PKG_VERSION"))).join(&file_name);
    // A failure counts for the file as it was then (its `Thumb::MTime`), like a thumbnail.
    if std::fs::read(&fail).ok().and_then(|data| super::thumb_cache::stored_mtime(&data)) == Some(mtime) {
        return None;
    }
    let cache_size = super::thumb_cache::CacheSize::for_px(size);
    let px = cache_size.px();
    let dir = root.join(cache_size.folder());
    create_private_dir(&dir).ok()?;
    let target = dir.join(&file_name);
    // The thumbnailer writes into a new folder of this run only (the only one it can write to in the sandbox);
    // `store` reads the result and writes the cache file itself. Without that folder there is no thumbnail: the
    // cache folder is never handed to a thumbnailer.
    let scratch = run_dir()?;
    // Ends in .png: some thumbnailers pick the output format from the extension.
    let tmp = scratch.join(&file_name);
    let ok = run(exec, path, &uri, &tmp, px) && store(&tmp, &target, &uri, mtime, meta.len(), px).is_some();
    let _ = std::fs::remove_dir_all(&scratch);
    if ok {
        return Some(target);
    }
    if let Some(parent) = fail.parent()
        && create_private_dir(parent).is_ok()
    {
        let _ = write_png(&fail, &image::RgbaImage::new(1, 1), &uri, mtime, meta.len());
    }
    None
}

/// The thumbnail of an image file made with filemar's own decoder (no thumbnailer for the type, or it failed), at
/// up to `size` px. It is stored in the shared cache like a thumbnailer's, in the size folder that holds `size`, so
/// it is decoded once and the other programs of the user find it too. `None` when the decoder does not read the
/// file; a thumbnail that cannot be stored is returned all the same.
pub(super) fn create_decoded(root: &Path, path: &Path, size: u32) -> Option<Image> {
    // Never thumbnail the thumbnail cache itself.
    if path.starts_with(root) {
        return None;
    }
    // The file as it is before it is read: the thumbnail counts for that time.
    let meta = std::fs::metadata(path).ok()?;
    let cache_size = super::thumb_cache::CacheSize::for_px(size);
    let decoded = crate::common::thumbnail::image_thumbnail(path, cache_size.px())?;
    let img = image::RgbaImage::from_raw(decoded.width, decoded.height, decoded.rgba)?;
    let stored = || {
        let mtime = super::thumb_cache::mtime_stamp(meta.modified().ok()?)?;
        let dir = root.join(cache_size.folder());
        create_private_dir(&dir).ok()?;
        let target = dir.join(super::thumb_cache::cache_name(path));
        // Written to a temporary file and renamed, so readers never see half a file.
        let part = target.with_extension("png.part");
        write_png(&part, &img, &xdg::file_uri(path), mtime, meta.len()).ok()?;
        std::fs::rename(&part, target).ok()
    };
    let _: Option<()> = stored();
    Some(crate::common::image_util::from_dynamic(image::DynamicImage::ImageRgba8(img), size))
}

/// Where one thumbnailer run writes: a new, empty folder in filemar's own temporary folder (runs on other workers
/// get folders of their own, so one thumbnailer never sees or changes another's output).
fn run_dir() -> Option<PathBuf> {
    use std::os::unix::fs::DirBuilderExt;
    // Counted here only; process-wide so no two thumbnailer runs share a folder.
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let base = crate::common::temp_dir::dir(&super::temp_folder::NativeTemp).ok()?.join("thumbnailer");
    create_private_dir(&base).ok()?;
    let dir = base.join(NEXT.fetch_add(1, Ordering::Relaxed).to_string());
    // Not recursive: the folder must be new.
    std::fs::DirBuilder::new().mode(0o700).create(&dir).ok()?;
    Some(dir)
}

/// Runs a thumbnailer command line with a time limit, in the sandbox when the system has one. Its codes expand from
/// bytes: paths go in whole, never split at spaces, and a name that is no UTF-8 stays as it is.
fn run(exec: &ExecLine<ThumbCode>, path: &Path, uri: &str, out: &Path, size: u32) -> bool {
    let size_text = size.to_string();
    let value = |code| {
        Some(Cow::Borrowed(match code {
            ThumbCode::Input => path.as_os_str().as_bytes(),
            ThumbCode::Uri => uri.as_bytes(),
            ThumbCode::Output => out.as_os_str().as_bytes(),
            ThumbCode::Size => size_text.as_bytes(),
        }))
    };
    let mut parts = exec.args().iter().filter_map(|arg| arg.expand(value)).map(OsString::from_vec);
    let Some(program) = parts.next() else { return false };
    let mut command = match (sandbox::available(), out.parent()) {
        (true, Some(out_dir)) => sandbox::command(&program, path, out_dir),
        _ => Command::new(program),
    };
    // A group of its own: at the time limit the whole group is stopped, also the programs the thumbnailer started
    // (a script running ffmpeg). In the sandbox that is bwrap, whose end ends everything inside it.
    use std::os::unix::process::CommandExt as _;
    command.process_group(0);
    let child = command.args(parts).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    let Ok(mut child) = child else { return false };
    if !exits_within(&mut child, TIMEOUT) {
        kill_group(&mut child);
        return false;
    }
    child.wait().is_ok_and(|status| status.success()) && out.is_file()
}

/// Waits until `child` ends or `limit` passes and returns whether it ended. The child's pidfd becomes readable
/// when it ends, so the wait is one `poll` that wakes at once – no sleeping in steps that would delay every
/// thumbnail.
fn exits_within(child: &mut Child, limit: Duration) -> bool {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    use rustix::process::{Pid, PidfdFlags, pidfd_open};
    let deadline = Instant::now() + limit;
    if let Ok(fd) = pidfd_open(Pid::from_child(child), PidfdFlags::empty()) {
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let Ok(timeout) = Timespec::try_from(left) else { break };
            match poll(&mut [PollFd::new(&fd, PollFlags::IN)], Some(&timeout)) {
                Ok(0) => return false,
                Ok(_) => return true,
                Err(rustix::io::Errno::INTR) => {}
                Err(_) => break,
            }
        }
    }
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return true,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(FALLBACK_POLL),
            _ => return false,
        }
    }
}

/// Reads the thumbnailer's output, scales it to the cache size and writes it with the standard's tags
/// (written to a temporary file and renamed, so readers never see half a file).
fn store(output: &Path, target: &Path, uri: &str, mtime: u64, len: u64, px: u32) -> Option<()> {
    // The content decides the format (a thumbnailer may write JPEG into a .png name).
    let img = image::ImageReader::open(output).ok()?.with_guessed_format().ok()?.decode().ok()?;
    let img = if img.width() > px || img.height() > px { img.thumbnail(px, px) } else { img };
    let part = target.with_extension("png.part");
    write_png(&part, &img.into_rgba8(), uri, mtime, len).ok()?;
    std::fs::rename(&part, target).ok()
}

fn write_png(path: &Path, img: &image::RgbaImage, uri: &str, mtime: u64, len: u64) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let file = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path)?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), img.width(), img.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let text = [("Thumb::URI", uri.to_owned()), ("Thumb::MTime", mtime.to_string()), ("Thumb::Size", len.to_string())];
    for (key, value) in text {
        encoder.add_text_chunk(key.to_owned(), value).map_err(std::io::Error::other)?;
    }
    encoder.add_text_chunk("Software".to_owned(), "filemar".to_owned()).map_err(std::io::Error::other)?;
    let mut writer = encoder.write_header().map_err(std::io::Error::other)?;
    writer.write_image_data(img.as_raw()).map_err(std::io::Error::other)?;
    writer.finish().map_err(std::io::Error::other)
}

/// The cache folders are private to the user (0700), as the standard asks.
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)
}

//! The desktop's thumbnailers (freedesktop `*.thumbnailer` files: ffmpegthumbnailer for videos, glycin for images,
//! gsf-office, …) and writing their results into the shared thumbnail cache, so filemar, Nautilus, Dolphin and
//! the file pickers all use the same thumbnails (Thumbnail Managing Standard).

use super::mime::MimeDb;
use super::thumbnailer_sandbox as sandbox;
use super::xdg;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, UNIX_EPOCH};

/// A thumbnailer that runs longer than this is stopped (a broken or huge file must not block a worker).
const TIMEOUT: Duration = Duration::from_secs(15);
/// How often a running thumbnailer is checked on kernels without pidfd (before 5.3); otherwise its end wakes the
/// waiting worker at once.
const FALLBACK_POLL: Duration = Duration::from_millis(15);

/// Thumbnailer command lines (`Exec=`) per MIME type.
struct Thumbnailers {
    by_mime: HashMap<String, String>,
}

fn thumbnailers() -> &'static Thumbnailers {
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

/// Adds the MIME types of one `.thumbnailer` file whose program is installed (types already known stay).
fn add_entry(text: &str, by_mime: &mut HashMap<String, String>) {
    let (mut exec, mut try_exec, mut types) = (None, None, None);
    for line in text.lines() {
        match line.split_once('=') {
            Some(("Exec", v)) => exec = Some(v.trim()),
            Some(("TryExec", v)) => try_exec = Some(v.trim()),
            Some(("MimeType", v)) => types = Some(v),
            _ => {}
        }
    }
    let (Some(exec), Some(types)) = (exec, types) else { return };
    let program = try_exec.or_else(|| exec.split_whitespace().next()).unwrap_or_default();
    if !installed(program) {
        return;
    }
    for mime in types.split(';').map(str::trim).filter(|m| !m.is_empty()) {
        by_mime.entry(mime.to_owned()).or_insert_with(|| exec.to_owned());
    }
}

fn installed(program: &str) -> bool {
    if program.contains('/') {
        return Path::new(program).is_file();
    }
    std::env::var_os("PATH").is_some_and(|paths| std::env::split_paths(&paths).any(|d| d.join(program).is_file()))
}

/// Cache folder for a request of `size` px: the smallest standard size that is big enough.
fn cache_folder(size: u32) -> (&'static str, u32) {
    const SIZES: [(&str, u32); 4] = [("normal", 128), ("large", 256), ("x-large", 512), ("xx-large", 1024)];
    SIZES.into_iter().find(|&(_, px)| px >= size).unwrap_or(SIZES[3])
}

/// Creates the thumbnail of `path` with the desktop's thumbnailer for its type and stores it in the shared cache
/// (`root`/<size folder>/<md5>.png). Returns the stored file, or `None` when there is no thumbnailer, it failed
/// or took too long (failures are remembered in `root`/fail/, as the standard asks).
pub fn create(root: &Path, path: &Path, size: u32) -> Option<PathBuf> {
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
    let mtime = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
    let uri = xdg::file_uri(path);
    let file_name = super::thumbnails::cache_name(path);
    let fail = root.join("fail").join(concat!("filemar-", env!("CARGO_PKG_VERSION"))).join(&file_name);
    // A failure counts for the file as it was then (its `Thumb::MTime`), like a thumbnail.
    if std::fs::read(&fail).ok().and_then(|data| super::thumbnails::stored_mtime(&data)) == Some(mtime) {
        return None;
    }
    let (folder, px) = cache_folder(size);
    let dir = root.join(folder);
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

/// Where one thumbnailer run writes: a new, empty folder in filemar's own temporary folder (runs on other workers
/// get folders of their own, so one thumbnailer never sees or changes another's output).
fn run_dir() -> Option<PathBuf> {
    use std::os::unix::fs::DirBuilderExt;
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let base = crate::temp::dir().ok()?.join("thumbnailer");
    create_private_dir(&base).ok()?;
    let dir = base.join(NEXT.fetch_add(1, Ordering::Relaxed).to_string());
    // Not recursive: the folder must be new.
    std::fs::DirBuilder::new().mode(0o700).create(&dir).ok()?;
    Some(dir)
}

/// Runs a thumbnailer command line (`%i` path, `%u` URI, `%o` output, `%s` size) with a time limit, in the
/// sandbox when the system has one.
fn run(exec: &str, path: &Path, uri: &str, out: &Path, size: u32) -> bool {
    let mut parts = exec.split_whitespace().map(|arg| expand(arg, path, uri, out, size));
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

/// Stops `child` and every process of its group (the child leads the group, `process_group(0)`).
fn kill_group(child: &mut Child) {
    use rustix::process::{Pid, Signal, kill_process_group};
    // The child is not reaped yet, so its id (and the group's) cannot belong to another process.
    let _ = kill_process_group(Pid::from_child(child), Signal::KILL);
    let _ = child.kill();
    let _ = child.wait();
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

/// One argument with its field codes replaced (paths go in whole, never split at spaces).
fn expand(arg: &str, path: &Path, uri: &str, out: &Path, size: u32) -> std::ffi::OsString {
    match arg {
        "%i" => return path.as_os_str().to_owned(),
        "%o" => return out.as_os_str().to_owned(),
        _ => {}
    }
    let mut s = String::with_capacity(arg.len());
    let mut chars = arg.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            s.push(c);
            continue;
        }
        match chars.next() {
            Some('i') => s.push_str(&path.to_string_lossy()),
            Some('u') => s.push_str(uri),
            Some('o') => s.push_str(&out.to_string_lossy()),
            Some('s') => s.push_str(&size.to_string()),
            Some('%') => s.push('%'),
            _ => {}
        }
    }
    s.into()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_codes_are_replaced() {
        let arg = expand("--size=%s%%", Path::new("/a b.mp4"), "file:///a%20b.mp4", Path::new("/o.png"), 256);
        assert_eq!(arg, "--size=256%");
    }

    #[test]
    fn the_wait_ends_when_the_child_ends_and_at_the_limit() {
        let mut quick = Command::new("true").spawn().unwrap();
        let start = Instant::now();
        assert!(exits_within(&mut quick, Duration::from_secs(5)));
        assert!(start.elapsed() < Duration::from_secs(2));
        let mut slow = Command::new("sleep").arg("5").spawn().unwrap();
        assert!(!exits_within(&mut slow, Duration::from_millis(50)));
        let _ = slow.kill();
        let _ = slow.wait();
    }

    #[test]
    fn stopping_a_thumbnailer_stops_the_programs_it_started() {
        use std::os::unix::process::CommandExt as _;
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        let mut child = Command::new("sh")
            .args(["-c", "sleep 30 & echo $! > \"$0\"; wait"])
            .arg(&pid_file)
            .process_group(0)
            .spawn()
            .unwrap();
        let start = Instant::now();
        let grandchild = loop {
            if let Some(pid) = std::fs::read_to_string(&pid_file).ok().and_then(|s| s.trim().parse::<i32>().ok()) {
                break rustix::process::Pid::from_raw(pid).unwrap();
            }
            assert!(start.elapsed() < Duration::from_secs(5), "the script did not start its child");
            std::thread::sleep(Duration::from_millis(10));
        };
        kill_group(&mut child);
        // The grandchild goes to init, which reaps it at once.
        let start = Instant::now();
        while rustix::process::test_kill_process(grandchild).is_ok() {
            assert!(start.elapsed() < Duration::from_secs(5), "the grandchild still runs");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn input_path_stays_one_argument() {
        let arg = expand("%i", Path::new("/my videos/a b.mp4"), "", Path::new("/o.png"), 128);
        assert_eq!(arg, "/my videos/a b.mp4");
    }

    #[test]
    fn entries_without_an_installed_program_are_ignored() {
        let mut map = HashMap::new();
        add_entry("[Thumbnailer Entry]\nTryExec=/nonexistent/thumb\nExec=thumb %i %o\nMimeType=video/mp4;\n", &mut map);
        assert!(map.is_empty());
    }

    #[test]
    fn installed_entries_map_their_types() {
        let mut map = HashMap::new();
        add_entry("[Thumbnailer Entry]\nExec=/bin/sh -c x %i %o\nMimeType=video/mp4;video/webm;\n", &mut map);
        assert_eq!(map.get("video/webm").map(String::as_str), Some("/bin/sh -c x %i %o"));
    }

    #[test]
    fn cache_folder_fits_the_request() {
        assert_eq!(cache_folder(200), ("large", 256));
    }

    #[test]
    fn written_thumbnails_carry_the_standard_tags() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("t.png");
        write_png(&file, &image::RgbaImage::new(2, 2), "file:///x.mp4", 42, 7).unwrap();
        let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&file).unwrap()));
        let reader = decoder.read_info().unwrap();
        let mtime = reader.info().uncompressed_latin1_text.iter().find(|t| t.keyword == "Thumb::MTime").unwrap();
        assert_eq!(mtime.text, "42");
    }

    /// Runs the real thumbnailer: `FILEMAR_TEST_VIDEO=<file> cargo test -p filemar-platform -- --ignored system_`.
    #[test]
    #[ignore]
    fn system_thumbnailer_fills_the_cache() {
        let video = PathBuf::from(std::env::var_os("FILEMAR_TEST_VIDEO").expect("FILEMAR_TEST_VIDEO"));
        let root = tempfile::tempdir().unwrap();
        let thumb = create(root.path(), &video, 256).expect("thumbnail created");
        assert!(image::open(thumb).unwrap().width() <= 256);
    }
}

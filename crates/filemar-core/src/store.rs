//! Where settings and the session live, and how they are read and written.
//!
//! - Folder: `%APPDATA%\filemar` on Windows, `~/.config/filemar` on Linux; `FILEMAR_CONFIG_DIR` overrides it.
//! - Writes are atomic: a temporary file next to the file is written, flushed and then renamed over it.
//! - A missing file gives the defaults. A value that cannot be read gives the default of its field only; a file
//!   that is no TOML / JSON at all, or that cannot be read (not UTF-8, locked, no permission), gives the defaults.
//!   In each case the file is kept as `<file>.bad` (when it can be copied) and the report says so.

pub(crate) mod lenient;

use serde::Serialize;
use serde::de::DeserializeOwned;
use std::io;
use std::path::{Path, PathBuf};

pub(crate) const SETTINGS_FILE: &str = "settings.toml";
pub(crate) const SESSION_FILE: &str = "session.json";

/// The config folder.
pub fn config_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("FILEMAR_CONFIG_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    dirs::config_dir().unwrap_or_else(std::env::temp_dir).join(crate::APP_NAME)
}

/// Local data that is not roamed (logs): `%LOCALAPPDATA%\filemar`, `~/.local/share/filemar`.
pub fn local_data_dir() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join(crate::APP_NAME)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Toml,
    Json,
}

impl Format {
    fn of(path: &Path) -> Format {
        if path.extension().is_some_and(|e| e == "json") { Format::Json } else { Format::Toml }
    }
}

/// What [`load_reporting`] had to leave out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Values that could not be read; their fields have the defaults ("theme", "saved_views./data").
    pub dropped: Vec<String>,
    /// The file could not be read at all (not TOML / JSON): everything has the defaults.
    pub unreadable: bool,
    /// The copy of the file as it was (`<file>.bad`), when something was left out.
    pub copy: Option<PathBuf>,
    /// Entries that were read but cannot be used, left out after reading ("tags": a tag without a name, which only
    /// a hand-edited file has). Not shown to the user; the app writes them to its trace log.
    pub unusable: Vec<String>,
}

impl Report {
    pub fn is_clean(&self) -> bool {
        self.dropped.is_empty() && !self.unreadable
    }
}

/// Reads `path`; a missing file gives `T::default()`, values that cannot be read give their field's default.
/// What was left out goes to stderr, since no caller shows it.
#[allow(clippy::print_stderr, reason = "core has no log of its own; the app's trace module is above it")]
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    let (value, report) = load_reporting(path);
    if report.unreadable {
        eprintln!("{}: cannot read, defaults in use", path.display());
    } else if !report.is_clean() {
        eprintln!("{}: left out: {}", path.display(), report.dropped.join(", "));
    }
    value
}

/// [`load`], telling what was left out instead of printing it (the caller shows it). The file is kept as
/// `<file>.bad` then: the next save writes it without those values.
pub(crate) fn load_reporting<T: DeserializeOwned + Default>(path: &Path) -> (T, Report) {
    let read = std::fs::read(path).and_then(|bytes| String::from_utf8(bytes).map_err(io::Error::other));
    let (value, mut report) = match read {
        Ok(text) => parse(&text, Format::of(path)),
        // Only a missing file means "nothing saved yet". A file that is there but cannot be read (not UTF-8, locked
        // by another program, no permission) is unreadable: the next save would replace it with the defaults.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return (T::default(), Report::default()),
        Err(_) => (T::default(), Report { unreadable: true, ..Report::default() }),
    };
    if !report.is_clean() {
        let copy = path.with_extension("bad");
        report.copy = std::fs::copy(path, &copy).is_ok().then_some(copy);
    }
    (value, report)
}

/// Reads `text` value by value (see [`lenient`]).
pub fn parse<T: DeserializeOwned + Default>(text: &str, format: Format) -> (T, Report) {
    let direct = match format {
        Format::Toml => toml::from_str::<T>(text).ok(),
        Format::Json => serde_json::from_str::<T>(text).ok(),
    };
    if let Some(value) = direct {
        return (value, Report::default());
    }
    // Not the common case: read it as a tree and take out what does not fit.
    let tree = match format {
        Format::Toml => toml::from_str::<serde_json::Value>(text).ok(),
        Format::Json => serde_json::from_str::<serde_json::Value>(text).ok(),
    };
    let unreadable = || (T::default(), Report { unreadable: true, ..Report::default() });
    let Some(mut tree) = tree.filter(serde_json::Value::is_object) else { return unreadable() };
    let dropped = lenient::prune::<T>(&mut tree);
    match serde_json::from_value::<T>(tree) {
        Ok(value) => (value, Report { dropped, ..Report::default() }),
        Err(_) => unreadable(),
    }
}

/// Writes `value` to `path`, creating the folder if needed. The file is complete or the old one: the text goes to
/// a temporary file of its own name next to it (two filemar processes do not share one), is flushed to the disk and
/// renamed over the file. A symbolic link stays one (dotfile managers): its target is written.
pub fn save<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let text = match Format::of(path) {
        Format::Toml => toml::to_string_pretty(value).map_err(io::Error::other)?,
        Format::Json => serde_json::to_string_pretty(value).map_err(io::Error::other)?,
    };
    write_atomic(path, text.as_bytes())
}

/// See [`save`].
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write as _;
    use std::sync::atomic::{AtomicU32, Ordering};
    static SEQUENCE: AtomicU32 = AtomicU32::new(0);

    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // Through a link (also a chain of them, also one whose target does not exist yet).
    let mut target = path.to_path_buf();
    for _ in 0..16 {
        let Ok(link) = std::fs::read_link(&target) else { break };
        target = target.parent().map(|dir| dir.join(&link)).unwrap_or(link);
    }
    let dir = target.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut name = std::ffi::OsString::from(".");
    name.push(target.file_name().unwrap_or_default());
    name.push(format!(".{}-{}.tmp", std::process::id(), SEQUENCE.fetch_add(1, Ordering::Relaxed)));
    let tmp = dir.join(name);
    let written = (|| {
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, &target)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
        return written;
    }
    // The rename itself reaches the disk with the folder (where a folder can be opened: not on Windows).
    if let Ok(folder) = std::fs::File::open(dir) {
        let _ = folder.sync_all();
    }
    Ok(())
}

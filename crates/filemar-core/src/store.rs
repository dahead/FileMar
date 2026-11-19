//! Where settings and the session live, and how they are read and written.
//!
//! - Folder: `%APPDATA%\filemar` on Windows, `~/.config/filemar` on Linux; `FILEMAR_CONFIG_DIR` overrides it.
//! - Writes are atomic: a temporary file next to the file is written, flushed and then renamed over it.
//! - A missing file gives the defaults. A value that cannot be read gives the default of its field only; a file
//!   that is no TOML / JSON at all, or that cannot be read (not UTF-8, locked, no permission), gives the defaults.
//!   In each case the file is kept as `<file>.bad` (when it can be copied) and the report says so.

pub mod lenient;

use serde::Serialize;
use serde::de::DeserializeOwned;
use std::io;
use std::path::{Path, PathBuf};

pub const SETTINGS_FILE: &str = "settings.toml";
pub const SESSION_FILE: &str = "session.json";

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
    /// Values that could not be read; their fields have the defaults ("theme", "folder_views./data").
    pub dropped: Vec<String>,
    /// The file could not be read at all (not TOML / JSON): everything has the defaults.
    pub unreadable: bool,
    /// The copy of the file as it was (`<file>.bad`), when something was left out.
    pub copy: Option<PathBuf>,
}

impl Report {
    pub fn is_clean(&self) -> bool {
        self.dropped.is_empty() && !self.unreadable
    }
}

/// Reads `path`; a missing file gives `T::default()`, values that cannot be read give their field's default.
/// What was left out goes to stderr, since no caller shows it.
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
pub fn load_reporting<T: DeserializeOwned + Default>(path: &Path) -> (T, Report) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    #[serde(default)]
    struct Sample {
        name: String,
        count: u32,
    }

    #[test]
    fn round_trip_both_formats() {
        let dir = tempfile::tempdir().unwrap();
        let value = Sample { name: "x".into(), count: 3 };
        for file in ["a.toml", "sub/b.json"] {
            let path = dir.path().join(file);
            save(&path, &value).unwrap();
            assert_eq!(load::<Sample>(&path), value);
        }
    }

    #[test]
    fn broken_or_missing_files_give_defaults() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load::<Sample>(&dir.path().join("none.toml")), Sample::default());
        let bad = dir.path().join("bad.toml");
        std::fs::write(&bad, "count = [").unwrap();
        let (value, report) = load_reporting::<Sample>(&bad);
        assert_eq!((value, report.unreadable), (Sample::default(), true));
        assert_eq!(report.copy, Some(bad.with_extension("bad")));
        assert!(bad.with_extension("bad").exists());
        let partial = dir.path().join("partial.toml");
        std::fs::write(&partial, "count = 7\nunknown = 1").unwrap();
        assert_eq!(load::<Sample>(&partial), Sample { name: String::new(), count: 7 });
    }

    /// A file that is there but cannot be read is not "nothing saved yet": the next save would overwrite it.
    #[test]
    fn a_file_that_cannot_be_read_is_reported_and_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("latin1.toml");
        // "Müller" in Latin-1: not UTF-8.
        std::fs::write(&path, b"name = \"M\xfcller\"").unwrap();
        let (value, report) = load_reporting::<Sample>(&path);
        assert_eq!((value, report.unreadable), (Sample::default(), true));
        assert_eq!(report.copy, Some(path.with_extension("bad")));
        assert!(path.with_extension("bad").exists());
    }

    #[test]
    fn one_bad_value_costs_only_its_field() {
        let dir = tempfile::tempdir().unwrap();
        for (file, text) in [("a.toml", "name = \"x\"\ncount = \"many\""), ("a.json", r#"{"name":"x","count":-1}"#)] {
            let path = dir.path().join(file);
            std::fs::write(&path, text).unwrap();
            let (value, report) = load_reporting::<Sample>(&path);
            assert_eq!(value, Sample { name: "x".into(), count: 0 }, "{file}");
            assert_eq!((report.dropped, report.unreadable), (vec!["count".to_owned()], false));
            assert!(path.with_extension("bad").exists());
        }
    }

    #[test]
    fn saving_leaves_no_temporary_file_and_replaces_the_old_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.toml");
        save(&path, &Sample { name: "old".into(), count: 1 }).unwrap();
        save(&path, &Sample { name: "new".into(), count: 2 }).unwrap();
        assert_eq!(load::<Sample>(&path).name, "new");
        let names: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, ["a.toml"]);
    }

    #[cfg(unix)]
    #[test]
    fn saving_through_a_symbolic_link_keeps_the_link() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("dotfiles/settings.toml");
        std::fs::create_dir_all(real.parent().unwrap()).unwrap();
        let link = dir.path().join("settings.toml");
        // Relative, as dotfile managers write them; the target does not exist yet.
        std::os::unix::fs::symlink("dotfiles/settings.toml", &link).unwrap();
        save(&link, &Sample { name: "x".into(), count: 3 }).unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        assert_eq!(load::<Sample>(&real).count, 3);
        save(&link, &Sample { name: "x".into(), count: 4 }).unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        assert_eq!(load::<Sample>(&link).count, 4);
    }
}

//! Where settings and the session live, and how they are read and written.
//!
//! - Folder: `%APPDATA%\filemar` on Windows, `~/.config/filemar` on Linux; `FILEMAR_CONFIG_DIR` overrides it.
//! - Writes are atomic: a temporary file next to the file is written, flushed and then renamed over it.
//! - A missing file gives the defaults. A value that cannot be read gives the default of its field only; a file
//!   that is no TOML / JSON at all, or that cannot be read (not UTF-8, locked, no permission), gives the defaults.
//!   In each case the file is kept next to it with the extension `.bad` (`settings.bad`, `session.bad`; when it can
//!   be copied) and the report says so.

pub(crate) mod lenient;
pub(crate) mod merge;
pub(crate) mod text;

use filemar_fs::ids::Pid;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::borrow::Cow;
use std::io;
use std::path::{Path, PathBuf};

/// A file filemar keeps in its config folder and reads back value by value ([`load`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoredFile {
    Settings,
    Session,
    TagIndex,
    /// The projects, tasks and sticky notes of the office view.
    Projects,
    /// What was found out about this computer once (the UI font).
    MachineCache,
    /// The windows a restarting process that did not own the session left for the process replacing it; named
    /// after the process that wrote it.
    RestartHandoff(Pid),
}

impl StoredFile {
    /// The file's name in the config folder.
    pub fn file_name(self) -> Cow<'static, str> {
        match self {
            StoredFile::Settings => "settings.toml".into(),
            StoredFile::Session => "session.json".into(),
            StoredFile::TagIndex => "tags.json".into(),
            StoredFile::Projects => "projects.json".into(),
            StoredFile::MachineCache => "machine.toml".into(),
            StoredFile::RestartHandoff(pid) => format!("restart-{pid}.json").into(),
        }
    }

    /// What the file is called in the trace log and in thread names ("settings", "tag-index").
    pub fn log_name(self) -> &'static str {
        match self {
            StoredFile::Settings => "settings",
            StoredFile::Session => "session",
            StoredFile::TagIndex => "tag-index",
            StoredFile::Projects => "projects",
            StoredFile::MachineCache => "machine-cache",
            StoredFile::RestartHandoff(_) => "restart-handoff",
        }
    }
}

/// The config folder: every path inside it is made here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigDir(PathBuf);

impl ConfigDir {
    /// The config folder of this process (`FILEMAR_CONFIG_DIR`, else the system's place for it).
    pub fn current() -> ConfigDir {
        ConfigDir::overriding()
            .unwrap_or_else(|| ConfigDir(dirs::config_dir().unwrap_or_else(std::env::temp_dir).join(crate::APP_NAME)))
    }

    /// The folder `FILEMAR_CONFIG_DIR` names.
    fn overriding() -> Option<ConfigDir> {
        std::env::var_os("FILEMAR_CONFIG_DIR").filter(|d| !d.is_empty()).map(|d| ConfigDir(PathBuf::from(d)))
    }

    /// This process has a config folder of its own (`FILEMAR_CONFIG_DIR`): it is another instance than the usual
    /// filemar and leaves alone what belongs to that one.
    pub fn is_overridden() -> bool {
        ConfigDir::overriding().is_some()
    }

    /// The folder itself (to show it, to open it).
    pub fn as_path(&self) -> &Path {
        &self.0
    }

    /// Where `file` is kept.
    pub fn file(&self, file: StoredFile) -> PathBuf {
        self.0.join(&*file.file_name())
    }

    /// Where the processes sharing this config folder leave their markers (single instance off).
    pub fn peers_dir(&self) -> PathBuf {
        self.0.join("peers")
    }

    /// Where the settings in use are kept before imported ones replace them.
    pub fn settings_before_import(&self) -> PathBuf {
        self.0.join("settings.before-import.toml")
    }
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

/// One step of the way to a stored value: a field's key or an entry's index in a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Segment {
    Key(String),
    Index(usize),
}

/// Where a value sits in a stored file; shown as `theme`, `saved_views./data`, `custom_commands[2]`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldPath(Vec<Segment>);

impl FieldPath {
    /// The path one step further down.
    pub fn child(&self, segment: Segment) -> FieldPath {
        let mut segments = self.0.clone();
        segments.push(segment);
        FieldPath(segments)
    }

    /// `paths` shown one after the other, separated by commas.
    pub fn list(paths: &[FieldPath]) -> String {
        paths.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")
    }
}

impl std::fmt::Display for FieldPath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (i, segment) in self.0.iter().enumerate() {
            match segment {
                Segment::Key(key) if i == 0 => f.write_str(key)?,
                Segment::Key(key) => write!(f, ".{key}")?,
                Segment::Index(index) => write!(f, "[{index}]")?,
            }
        }
        Ok(())
    }
}

/// How much of a stored file could be read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum LoadState {
    /// All of it (or there was no file).
    #[default]
    Clean,
    /// All but these values; their fields have the defaults.
    Pruned(Vec<FieldPath>),
    /// Nothing (not TOML / JSON, not UTF-8, locked, no permission): everything has the defaults.
    Unreadable,
}

/// What [`load`] had to leave out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub state: LoadState,
    /// The copy of the file as it was (`<file>.bad`), when something was left out.
    pub copy: Option<PathBuf>,
}

impl Report {
    pub fn is_clean(&self) -> bool {
        self.state == LoadState::Clean
    }

    fn of(state: LoadState) -> Report {
        Report { state, copy: None }
    }
}

/// Reads `path`; a missing file gives `T::default()`, values that cannot be read give their field's default. The
/// report tells what was left out (core does not log: the caller shows or logs it). The file is kept as
/// `<file>.bad` then: the next save writes it without those values.
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> (T, Report) {
    let read = std::fs::read(path).and_then(|bytes| String::from_utf8(bytes).map_err(io::Error::other));
    let (value, mut report) = match read {
        Ok(text) => parse(&text, Format::of(path)),
        // Only a missing file means "nothing saved yet". A file that is there but cannot be read (not UTF-8, locked
        // by another program, no permission) is unreadable: the next save would replace it with the defaults.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return (T::default(), Report::default()),
        Err(_) => (T::default(), Report::of(LoadState::Unreadable)),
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
    let unreadable = || (T::default(), Report::of(LoadState::Unreadable));
    let Some(mut tree) = tree.filter(serde_json::Value::is_object) else { return unreadable() };
    let Some(dropped) = lenient::prune::<T>(&mut tree) else { return unreadable() };
    match serde_json::from_value::<T>(tree) {
        Ok(value) => (value, Report::of(LoadState::Pruned(dropped))),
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
    // Counted here only; process-wide so two writers never share a temporary name.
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

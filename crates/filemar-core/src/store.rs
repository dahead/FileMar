//! Where settings and the session live, and how they are read and written.
//!
//! - Folder: `%APPDATA%\filemar` on Windows, `~/.config/filemar` on Linux; `FILEMAR_CONFIG_DIR` overrides it.
//! - Writes are atomic: `<file>.tmp` is written and then renamed over the file.
//! - A file that is missing or cannot be parsed gives the defaults (a broken file is kept as `<file>.bad`).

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

/// Reads `path`; missing or invalid files give `T::default()`.
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    let Ok(text) = std::fs::read_to_string(path) else { return T::default() };
    let parsed = match Format::of(path) {
        Format::Toml => toml::from_str(&text).map_err(|e| e.to_string()),
        Format::Json => serde_json::from_str(&text).map_err(|e| e.to_string()),
    };
    parsed.unwrap_or_else(|e| {
        eprintln!("{}: {e}; using defaults", path.display());
        let _ = std::fs::copy(path, path.with_extension("bad"));
        T::default()
    })
}

/// Writes `value` to `path` atomically, creating the folder if needed.
pub fn save<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let text = match Format::of(path) {
        Format::Toml => toml::to_string_pretty(value).map_err(io::Error::other)?,
        Format::Json => serde_json::to_string_pretty(value).map_err(io::Error::other)?,
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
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
        std::fs::write(&bad, "count = \"not a number\"").unwrap();
        assert_eq!(load::<Sample>(&bad), Sample::default());
        assert!(bad.with_extension("bad").exists());
        let partial = dir.path().join("partial.toml");
        std::fs::write(&partial, "count = 7\nunknown = 1").unwrap();
        assert_eq!(load::<Sample>(&partial), Sample { name: String::new(), count: 7 });
    }
}

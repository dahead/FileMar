//! The configuration file of the OneDrive client for Linux ("onedrive" by abraunegg): `key = "value"` per line (no
//! I/O; the platform layer finds and reads the files).

use std::path::{Path, PathBuf};

/// The folder in the home folder the client keeps unless it is told another.
const DEFAULT_SYNC_DIR: &str = "OneDrive";

/// The folder the client keeps in sync by the content of its configuration file (empty: there is none), for a user
/// with the home folder `home`.
pub fn onedrive_sync_dir(config: &str, home: &Path) -> PathBuf {
    let value = |line: &str| {
        let (key, value) = line.split_once('=')?;
        let value = value.trim().strip_prefix('"')?.strip_suffix('"')?;
        (key.trim() == "sync_dir" && !value.trim().is_empty()).then(|| value.to_owned())
    };
    // The client goes by the last line when several say it.
    let dir = config.lines().filter_map(value).next_back().unwrap_or_else(|| DEFAULT_SYNC_DIR.to_owned());
    // A path that does not start at the root is meant from the home folder.
    let dir = match dir.strip_prefix('~') {
        Some("") => home.to_owned(),
        Some(rest) if rest.starts_with('/') => home.join(rest.trim_start_matches('/')),
        _ => home.join(&dir),
    };
    filemar_fs::path::trim_trailing_separator(&dir)
}

//! XDG base directories and file URIs.

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

fn env_dir(var: &str, default: &str) -> PathBuf {
    match std::env::var_os(var).map(PathBuf::from) {
        Some(p) if p.is_absolute() => p,
        _ => home().join(default),
    }
}

pub fn config_home() -> PathBuf {
    env_dir("XDG_CONFIG_HOME", ".config")
}

pub fn data_home() -> PathBuf {
    env_dir("XDG_DATA_HOME", ".local/share")
}

pub fn cache_home() -> PathBuf {
    env_dir("XDG_CACHE_HOME", ".cache")
}

/// `$XDG_DATA_HOME` followed by `$XDG_DATA_DIRS` (default `/usr/local/share:/usr/share`), most important first.
pub fn data_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![data_home()];
    let system = std::env::var("XDG_DATA_DIRS").ok().filter(|v| !v.is_empty());
    let system = system.as_deref().unwrap_or("/usr/local/share:/usr/share");
    dirs.extend(system.split(':').filter(|d| d.starts_with('/')).map(PathBuf::from));
    dirs
}

/// `$XDG_CONFIG_HOME` followed by `$XDG_CONFIG_DIRS` (default `/etc/xdg`).
pub fn config_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![config_home()];
    let system = std::env::var("XDG_CONFIG_DIRS").ok().filter(|v| !v.is_empty());
    dirs.extend(system.as_deref().unwrap_or("/etc/xdg").split(':').filter(|d| d.starts_with('/')).map(PathBuf::from));
    dirs
}

/// Characters kept as they are in a file URI path (RFC 3986 unreserved plus `/`).
const URI_PATH: &AsciiSet = &NON_ALPHANUMERIC.remove(b'/').remove(b'-').remove(b'_').remove(b'.').remove(b'~');

/// `file://` URI of an absolute path, percent-encoded byte by byte (also for non-UTF-8 names).
pub fn file_uri(path: &Path) -> String {
    let bytes = path.as_os_str().as_bytes();
    let mut uri = String::from("file://");
    for chunk in bytes.utf8_chunks() {
        uri.extend(utf8_percent_encode(chunk.valid(), URI_PATH));
        for b in chunk.invalid() {
            uri.push_str(&format!("%{b:02X}"));
        }
    }
    uri
}

/// Path of a `file://` URI (`file:///a`, `file://localhost/a`); `None` for other schemes and hosts.
pub fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    let bytes: Vec<u8> = percent_decode_str(rest).collect();
    Some(PathBuf::from(OsStr::from_bytes(&bytes)))
}

/// The user's language for localized keys (`de_DE.UTF-8` -> `de_DE`, `de`).
pub fn languages() -> Vec<String> {
    let raw = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|v| std::env::var(v).ok().filter(|s| !s.is_empty()));
    let Some(raw) = raw else { return Vec::new() };
    let base = raw.split(['.', '@']).next().unwrap_or("");
    let mut langs = vec![base.to_owned()];
    if let Some((lang, _)) = base.split_once('_') {
        langs.push(lang.to_owned());
    }
    langs.retain(|l| !l.is_empty() && l != "C" && l != "POSIX");
    langs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uris() {
        let path = Path::new("/home/u/Ärger & Co/a b#.txt");
        let uri = file_uri(path);
        assert_eq!(uri, "file:///home/u/%C3%84rger%20%26%20Co/a%20b%23.txt");
        assert_eq!(uri_to_path(&uri).unwrap(), path);
        assert_eq!(uri_to_path("file://localhost/tmp").unwrap(), Path::new("/tmp"));
        assert_eq!(uri_to_path("sftp://host/tmp"), None);
        let raw = Path::new(OsStr::from_bytes(b"/tmp/\xff"));
        assert_eq!(file_uri(raw), "file:///tmp/%FF");
        assert_eq!(uri_to_path("file:///tmp/%FF").unwrap(), raw);
    }
}

//! XDG base directories and file URIs.

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

pub(super) fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

fn env_dir(var: &str, default: &str) -> PathBuf {
    match std::env::var_os(var).map(PathBuf::from) {
        Some(p) if p.is_absolute() => p,
        _ => home().join(default),
    }
}

pub(crate) fn config_home() -> PathBuf {
    env_dir("XDG_CONFIG_HOME", ".config")
}

pub(crate) fn data_home() -> PathBuf {
    env_dir("XDG_DATA_HOME", ".local/share")
}

pub(crate) fn cache_home() -> PathBuf {
    env_dir("XDG_CACHE_HOME", ".cache")
}

/// `$XDG_DATA_HOME` followed by `$XDG_DATA_DIRS` (default `/usr/local/share:/usr/share`), most important first.
pub(crate) fn data_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![data_home()];
    let system = std::env::var("XDG_DATA_DIRS").ok().filter(|v| !v.is_empty());
    let system = system.as_deref().unwrap_or("/usr/local/share:/usr/share");
    dirs.extend(system.split(':').filter(|d| d.starts_with('/')).map(PathBuf::from));
    dirs
}

/// `$XDG_CONFIG_HOME` followed by `$XDG_CONFIG_DIRS` (default `/etc/xdg`).
pub(crate) fn config_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![config_home()];
    let system = std::env::var("XDG_CONFIG_DIRS").ok().filter(|v| !v.is_empty());
    dirs.extend(system.as_deref().unwrap_or("/etc/xdg").split(':').filter(|d| d.starts_with('/')).map(PathBuf::from));
    dirs
}

/// Characters kept as they are in a file URI path: GLib's set for paths (`g_filename_to_uri`), the RFC 3986
/// unreserved characters plus `/` and the sub-delims `!$&'()*+,=:@` (not `;`). The thumbnail cache is keyed by the
/// MD5 of this URI, so it must match GLib's byte for byte to share thumbnails with Nautilus and Dolphin.
const URI_PATH: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'/')
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~')
    .remove(b'!')
    .remove(b'$')
    .remove(b'&')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')')
    .remove(b'*')
    .remove(b'+')
    .remove(b',')
    .remove(b'=')
    .remove(b':')
    .remove(b'@');

/// `file://` URI of an absolute path, percent-encoded byte by byte (also for non-UTF-8 names).
pub(crate) fn file_uri(path: &Path) -> String {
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
pub(crate) fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    let bytes: Vec<u8> = percent_decode_str(rest).collect();
    Some(PathBuf::from(OsStr::from_bytes(&bytes)))
}

/// The message language from the environment (`LC_ALL`, `LC_MESSAGES`, `LANGUAGE`, `LANG`, the first one set and
/// not `C` / `POSIX`), e.g. "de_DE.UTF-8"; empty when none is set.
pub(super) fn message_locale() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANGUAGE", "LANG"]
        .iter()
        .filter_map(|var| std::env::var(var).ok())
        .map(|value| value.split(':').next().unwrap_or("").to_owned())
        .find(|value| !value.is_empty() && value != "C" && value != "POSIX")
        .unwrap_or_default()
}

/// The user's language for localized keys, from [`message_locale`] (`de_DE.UTF-8` -> `de_DE`, `de`).
pub(super) fn languages() -> Vec<String> {
    let raw = message_locale();
    let base = raw.split(['.', '@']).next().unwrap_or("");
    let mut langs = vec![base.to_owned()];
    if let Some((lang, _)) = base.split_once('_') {
        langs.push(lang.to_owned());
    }
    langs.retain(|l| !l.is_empty());
    langs
}

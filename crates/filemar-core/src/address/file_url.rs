//! `file:` URLs as paths, and percent-decoding.

use super::{drive_rooted, is_drive};
use crate::copy_path::PathStyle;
use std::path::PathBuf;

/// The path of a `file:` URL, percent-decoded: `file:///C:/a%20b` → `C:\a b`, `file://server/share/x` →
/// `\\server\share\x` (Windows); `file:///home/me` → `/home/me` (Unix, a host other than `localhost` is kept as
/// `//host/…`). A drive in the host's place (`file://C:/x`, as some programs write it) starts the path, a drive alone
/// is its root (`file:///C:` → `C:\`). `None` for other URLs or text that does not decode to UTF-8.
pub(super) fn file_url_path(url: &str, style: PathStyle) -> Option<PathBuf> {
    let scheme = url.get(..5)?;
    if !scheme.eq_ignore_ascii_case("file:") {
        return None;
    }
    let rest = &url[5..];
    let (host, path) = match rest.strip_prefix("//") {
        Some(authority) => match authority.find('/') {
            Some(at) => (&authority[..at], &authority[at..]),
            None => (authority, ""),
        },
        // `file:/home/me` and `file:C:/x` have no authority.
        None => ("", rest),
    };
    let path = String::from_utf8(percent_decode(path.as_bytes())).ok()?;
    let (host, path) = if is_drive(host) { ("", format!("/{host}{path}")) } else { (host, path) };
    let host = if host.eq_ignore_ascii_case("localhost") { "" } else { host };
    Some(PathBuf::from(match style {
        PathStyle::Windows => {
            let path = path.replace('/', "\\");
            let drive = path.trim_start_matches('\\');
            if !host.is_empty() {
                format!(r"\\{host}\{drive}")
            } else if drive.as_bytes().get(1) == Some(&b':') {
                drive_rooted(drive).into_owned()
            } else {
                path
            }
        }
        PathStyle::Unix if host.is_empty() => path,
        PathStyle::Unix => format!("//{host}{path}"),
    }))
}

/// `%xx` escapes replaced by their bytes; anything else (also a malformed escape) stays as it is.
fn percent_decode(text: &[u8]) -> Vec<u8> {
    let hex = |b: u8| (b as char).to_digit(16);
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if text[i] == b'%'
            && let (Some(h), Some(l)) = (text.get(i + 1).and_then(|&b| hex(b)), text.get(i + 2).and_then(|&b| hex(b)))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
            continue;
        }
        out.push(text[i]);
        i += 1;
    }
    out
}

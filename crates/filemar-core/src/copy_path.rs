//! Text for "Copy path" and its variants (name, folder, quoted, file URI, forward slashes). Pure string work; the
//! platform's path flavor comes in as [`PathStyle`].

use std::fmt::Write;

/// What "Copy path as" puts on the clipboard for each path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PathFormat {
    /// The full path (one per line).
    Full,
    /// The file name only.
    Name,
    /// The folder containing the item.
    Folder,
    /// Quoted for a shell, all on one line separated by spaces.
    Quoted,
    /// `file:///…` with percent-encoding.
    Uri,
    /// Backslashes replaced by `/` (Windows paths for tools that want forward slashes).
    ForwardSlashes,
}

/// Path flavor of the platform: Windows (`C:\x`, `\\server\share`) or Unix (`/x`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathStyle {
    Windows,
    Unix,
}

impl PathStyle {
    /// The style of the running platform.
    pub fn native() -> PathStyle {
        if std::path::MAIN_SEPARATOR == '\\' { PathStyle::Windows } else { PathStyle::Unix }
    }
}

/// The clipboard text for `paths` in `format`.
pub fn format_paths<'a>(paths: impl IntoIterator<Item = &'a str>, format: PathFormat, style: PathStyle) -> String {
    let mut out = String::new();
    let separator = if format == PathFormat::Quoted { " " } else { "\n" };
    for (i, path) in paths.into_iter().enumerate() {
        if i > 0 {
            out.push_str(separator);
        }
        match format {
            PathFormat::Full => out.push_str(path),
            PathFormat::Name => out.push_str(name(path, style)),
            PathFormat::Folder => out.push_str(folder(path, style)),
            PathFormat::Quoted => quote(&mut out, path, style),
            PathFormat::Uri => uri(&mut out, path, style),
            PathFormat::ForwardSlashes => out.extend(path.chars().map(|c| if c == '\\' { '/' } else { c })),
        }
    }
    out
}

fn is_separator(c: char, style: PathStyle) -> bool {
    c == '/' || (style == PathStyle::Windows && c == '\\')
}

fn trimmed(path: &str, style: PathStyle) -> &str {
    let t = path.trim_end_matches(|c| is_separator(c, style));
    if t.is_empty() || (style == PathStyle::Windows && t.ends_with(':')) { path } else { t }
}

fn name(path: &str, style: PathStyle) -> &str {
    let t = trimmed(path, style);
    match t.rfind(|c| is_separator(c, style)) {
        Some(i) if i + 1 < t.len() => &t[i + 1..],
        _ => t,
    }
}

fn folder(path: &str, style: PathStyle) -> &str {
    let t = trimmed(path, style);
    match t.rfind(|c| is_separator(c, style)) {
        // Keep the root's separator: `/x` -> `/`, `C:\x` -> `C:\`.
        Some(i) if i == 0 || (style == PathStyle::Windows && t[..i].ends_with(':')) => &t[..=i],
        Some(i) => &t[..i],
        None => t,
    }
}

fn quote(out: &mut String, path: &str, style: PathStyle) {
    match style {
        // cmd and PowerShell both take double quotes; `"` cannot occur in Windows names.
        PathStyle::Windows => {
            out.push('"');
            out.push_str(path);
            out.push('"');
        }
        // POSIX shells: single quotes, an embedded `'` becomes `'\''`.
        PathStyle::Unix => {
            out.push('\'');
            out.push_str(&path.replace('\'', "'\\''"));
            out.push('\'');
        }
    }
}

fn uri(out: &mut String, path: &str, style: PathStyle) {
    out.push_str("file://");
    let rest = match style {
        PathStyle::Windows => {
            if let Some(unc) = path.strip_prefix("\\\\") {
                // `\\server\share\x` -> `file://server/share/x`
                unc
            } else {
                out.push('/');
                path
            }
        }
        PathStyle::Unix => path,
    };
    for &b in rest.as_bytes() {
        match b {
            b'\\' if style == PathStyle::Windows => out.push('/'),
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => out.push(b as char),
            _ => {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PathFormat::*;
    use PathStyle::*;

    fn one(path: &str, format: PathFormat, style: PathStyle) -> String {
        format_paths([path], format, style)
    }

    #[test]
    fn full_paths_one_per_line() {
        assert_eq!(format_paths(["/a", "/b"], Full, Unix), "/a\n/b");
    }

    #[test]
    fn name_of_unix_and_windows_paths() {
        assert_eq!(one("/home/u/a.txt", Name, Unix), "a.txt");
        assert_eq!(one("C:\\x\\y\\", Name, Windows), "y");
        assert_eq!(one("C:\\", Name, Windows), "C:\\");
    }

    #[test]
    fn folder_keeps_the_root_separator() {
        assert_eq!(one("/a", Folder, Unix), "/");
        assert_eq!(one("/a/b", Folder, Unix), "/a");
        assert_eq!(one("C:\\a", Folder, Windows), "C:\\");
        assert_eq!(one("\\\\srv\\share\\x", Folder, Windows), "\\\\srv\\share");
    }

    #[test]
    fn quoted_paths_on_one_line() {
        assert_eq!(format_paths(["/a b", "/it's"], Quoted, Unix), "'/a b' '/it'\\''s'");
        assert_eq!(format_paths(["C:\\a b", "D:\\c"], Quoted, Windows), "\"C:\\a b\" \"D:\\c\"");
    }

    #[test]
    fn file_uris_are_percent_encoded() {
        assert_eq!(one("/home/u/a b#.txt", Uri, Unix), "file:///home/u/a%20b%23.txt");
        assert_eq!(one("C:\\a b\\ü", Uri, Windows), "file:///C:/a%20b/%C3%BC");
        assert_eq!(one("\\\\srv\\share\\x", Uri, Windows), "file://srv/share/x");
    }

    #[test]
    fn forward_slashes_replace_backslashes() {
        assert_eq!(one("C:\\a\\b", ForwardSlashes, Windows), "C:/a/b");
    }
}

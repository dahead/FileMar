//! Text for "Copy path" and "Copy name". Pure string work; the platform's path flavor comes in as [`PathStyle`].

/// What "Copy path" / "Copy name" puts on the clipboard for each path (one per line).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PathFormat {
    /// The full path.
    Full,
    /// The file name only.
    Name,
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
    for (i, path) in paths.into_iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        match format {
            PathFormat::Full => out.push_str(path),
            PathFormat::Name => out.push_str(name(path, style)),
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
}

//! Text for "Copy path" and "Copy name", and the platform's path flavor ([`PathStyle`]) that other text work takes.

use filemar_fs::path::name_of;
use std::path::Path;

/// What "Copy path" / "Copy name" puts on the clipboard for each path (one per line).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PathFormat {
    /// The full path.
    Full,
    /// The file name only.
    Name,
}

/// Path flavor of the platform: Windows (`C:\x`, `\\server\share`) or Unix (`/x`, Linux and macOS).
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

/// The clipboard text for `paths` in `format`, one per line.
pub fn format_paths<'a>(paths: impl IntoIterator<Item = &'a Path>, format: PathFormat) -> String {
    let mut out = String::new();
    for (i, path) in paths.into_iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        match format {
            PathFormat::Full => out.push_str(&path.to_string_lossy()),
            PathFormat::Name => out.push_str(&name_of(path)),
        }
    }
    out
}

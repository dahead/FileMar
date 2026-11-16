//! Path comparison rules. Windows compares paths case-insensitively, Linux exactly; the platform layer
//! says which rule applies ([`PathCase`]), so core code stays free of `#[cfg(target_os)]`.

use std::borrow::Cow;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PathCase {
    /// Linux: `a.txt` and `A.txt` are different files.
    #[default]
    Sensitive,
    /// Windows: `a.txt` and `A.txt` are the same file.
    Insensitive,
}

impl PathCase {
    /// Comparison key for a path or name: lowercase when insensitive, unchanged otherwise.
    pub fn key<'a>(self, s: &'a str) -> Cow<'a, str> {
        match self {
            PathCase::Insensitive if s.chars().any(char::is_uppercase) => Cow::Owned(s.to_lowercase()),
            _ => Cow::Borrowed(s),
        }
    }

    pub fn eq(self, a: &str, b: &str) -> bool {
        match self {
            PathCase::Sensitive => a == b,
            PathCase::Insensitive => a.len() == b.len() && a.eq_ignore_ascii_case(b) || self.key(a) == self.key(b),
        }
    }

    /// [`PathCase::eq`] for OS names; a name that is not valid Unicode only equals itself.
    pub fn os_eq(self, a: &OsStr, b: &OsStr) -> bool {
        match (a.to_str(), b.to_str()) {
            (Some(a), Some(b)) => self.eq(a, b),
            _ => a == b,
        }
    }

    /// Key of a path with trailing separators removed (except at the root), used for maps keyed by path.
    pub fn path_key(self, path: &Path) -> String {
        self.key(&trim_trailing_separator(path).to_string_lossy()).into_owned()
    }

    /// True if `path` is `ancestor` or lies below it.
    pub fn is_under(self, path: &Path, ancestor: &Path) -> bool {
        let (p, a) = (self.path_key(path), self.path_key(ancestor));
        let mut components = Path::new(&p).components();
        Path::new(&a).components().all(|c| components.next() == Some(c))
    }
}

/// Removes trailing separators: `C:\data\` -> `C:\data`, but `C:\` and `/` stay.
pub fn trim_trailing_separator(path: &Path) -> PathBuf {
    path.components().collect()
}

/// Resolves `.` and `..` without touching the disk (a link target relative to the link's folder): `/a/b/../c`
/// -> `/a/c`. `..` above the root is dropped.
pub fn normalize(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !matches!(out.components().next_back(), None | Some(Component::RootDir | Component::Prefix(_))) {
                    out.pop();
                }
            }
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_resolves_dots() {
        assert_eq!(normalize(Path::new("/a/b/./../c")), PathBuf::from("/a/c"));
    }

    #[test]
    fn normalize_stops_at_the_root() {
        assert_eq!(normalize(Path::new("/../x")), PathBuf::from("/x"));
    }

    #[test]
    fn keys_and_equality() {
        assert_eq!(PathCase::Insensitive.key("Ärger.TXT"), "ärger.txt");
        assert_eq!(PathCase::Sensitive.key("A"), "A");
        assert!(PathCase::Insensitive.eq("ÄRGER", "ärger"));
        assert!(!PathCase::Sensitive.eq("a", "A"));
    }

    #[test]
    fn under() {
        let case = PathCase::Insensitive;
        assert!(case.is_under(Path::new("/data/Sub/x"), Path::new("/DATA/sub")));
        assert!(case.is_under(Path::new("/data"), Path::new("/data/")));
        assert!(!case.is_under(Path::new("/database"), Path::new("/data")));
        assert!(!PathCase::Sensitive.is_under(Path::new("/Data/x"), Path::new("/data")));
    }

    #[test]
    fn trailing_separator() {
        assert_eq!(trim_trailing_separator(Path::new("/a/b/")), Path::new("/a/b"));
        assert_eq!(trim_trailing_separator(Path::new("/")), Path::new("/"));
    }
}

//! Path comparison rules. Windows and macOS compare paths case-insensitively, Linux exactly; the platform layer
//! says which rule applies ([`PathCase`]), so core code stays free of `#[cfg(target_os)]`. A path's comparison key
//! ([`PathKey`]) is what maps keyed by path use.

use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::ffi::OsStr;
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PathCase {
    /// Linux: `a.txt` and `A.txt` are different files.
    #[default]
    Sensitive,
    /// Windows and macOS (as volumes are formatted by default): `a.txt` and `A.txt` are the same file.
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
    pub fn path_key(self, path: &Path) -> PathKey {
        PathKey(self.key(&trim_trailing_separator(path).to_string_lossy()).into_owned())
    }

    /// True if `a` and `b` name the same place: compared component by component with [`PathCase::os_eq`], so
    /// trailing separators do not count and a name that is not valid Unicode only equals itself. Allocates nothing.
    pub fn same_path(self, a: &Path, b: &Path) -> bool {
        let (mut a, mut b) = (a.components(), b.components());
        loop {
            match (a.next(), b.next()) {
                (None, None) => return true,
                (Some(x), Some(y)) if self.os_eq(x.as_os_str(), y.as_os_str()) => {}
                _ => return false,
            }
        }
    }

    /// True if `path` is `ancestor` or lies below it (component by component, like [`PathCase::same_path`]).
    pub fn is_under(self, path: &Path, ancestor: &Path) -> bool {
        let mut components = path.components();
        ancestor.components().all(|a| components.next().is_some_and(|c| self.os_eq(a.as_os_str(), c.as_os_str())))
    }

    /// Where `path` is after `from` was renamed or moved to `to`: the same place below `to`; `None` when `path` is
    /// neither `from` nor below it.
    pub fn rebase(self, path: &Path, from: &Path, to: &Path) -> Option<PathBuf> {
        let rest = || path.components().skip(from.components().count()).collect::<PathBuf>();
        // `to` itself without a trailing separator (joining an empty rest would add one).
        let moved = |rest: PathBuf| if rest.as_os_str().is_empty() { to.to_path_buf() } else { to.join(rest) };
        self.is_under(path, from).then(|| moved(rest()))
    }
}

/// The comparison key of a path ([`PathCase::path_key`]): two paths of one place have one key. Stored as its text
/// where a map keyed by path is saved; such a map is keyed again after loading, when the path case is known.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PathKey(String);

impl PathKey {
    /// The key as a path (lowercase where the path case ignores case), to compare its parts.
    pub fn as_path(&self) -> &Path {
        Path::new(&self.0)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PathKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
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

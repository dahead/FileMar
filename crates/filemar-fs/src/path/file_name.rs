//! One part of a path, checked once where the name comes in (a server's listing, a typed name): never empty, `.` or
//! `..`, and without `/`, `\` or NUL. A hostile server could otherwise send `../../.bashrc`, and a download would write
//! outside its target; a `\` would be read as a separator on Windows.

use std::ffi::OsStr;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FileName(Box<str>);

impl FileName {
    /// `name` as one path part, `None` when it is no plain name (see the module).
    pub fn new(name: &str) -> Option<FileName> {
        let plain = !matches!(name, "" | "." | "..") && !name.contains(['/', '\\', '\0']);
        plain.then(|| FileName(name.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for FileName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for FileName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl AsRef<OsStr> for FileName {
    fn as_ref(&self) -> &OsStr {
        OsStr::new(&*self.0)
    }
}

//! A path on a server: absolute and normalized (`/` is the server's root, `..` never climbs above it), made of
//! `/`-separated parts. Text only where a protocol sends it or filemar writes a server folder's address.

use crate::path::FileName;
use std::fmt;

/// Kept as its text (`/a/b`, the root `/`), which is always normalized: no empty, `.` or `..` parts and no trailing
/// `/` but the root's.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ServerPath(String);

impl Default for ServerPath {
    fn default() -> Self {
        ServerPath::root()
    }
}

impl ServerPath {
    pub fn root() -> ServerPath {
        ServerPath("/".to_owned())
    }

    /// The path a server or a typed address names: `/a//b/./c/` → `/a/b/c`, `..` steps up (never above the root), a
    /// path without a leading `/` counts from the root.
    pub fn normalized(text: &str) -> ServerPath {
        let mut out = String::with_capacity(text.len() + 1);
        for part in text.split('/') {
            match part {
                "" | "." => {}
                ".." => out.truncate(out.rfind('/').unwrap_or(0)),
                part => {
                    out.push('/');
                    out.push_str(part);
                }
            }
        }
        if out.is_empty() {
            out.push('/');
        }
        ServerPath(out)
    }

    pub fn is_root(&self) -> bool {
        self.0 == "/"
    }

    /// The item `name` in this folder.
    pub fn join(&self, name: &FileName) -> ServerPath {
        let mut path = String::with_capacity(self.0.len() + 1 + name.as_str().len());
        path.push_str(&self.0);
        if !self.is_root() {
            path.push('/');
        }
        path.push_str(name.as_str());
        ServerPath(path)
    }

    /// The folder this item is in; `None` for the root.
    pub fn parent(&self) -> Option<ServerPath> {
        if self.is_root() {
            return None;
        }
        let cut = self.0.rfind('/').unwrap_or(0);
        Some(if cut == 0 { ServerPath::root() } else { ServerPath(self.0[..cut].to_owned()) })
    }

    /// The last part; `None` for the root.
    pub fn name(&self) -> Option<&str> {
        self.parts().next_back()
    }

    /// The parts from the root down (none for the root).
    pub fn parts(&self) -> impl DoubleEndedIterator<Item = &str> {
        self.0.split('/').filter(|p| !p.is_empty())
    }

    /// True if this is `folder` or lies below it.
    pub fn is_under(&self, folder: &ServerPath) -> bool {
        folder.is_root() || self.0.strip_prefix(&folder.0).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }

    /// Where this path is after `from` was renamed or moved to `to`; `None` when it is neither `from` nor below it.
    pub fn rebased(&self, from: &ServerPath, to: &ServerPath) -> Option<ServerPath> {
        if !self.is_under(from) {
            return None;
        }
        let rest = if from.is_root() { &self.0[..] } else { &self.0[from.0.len()..] };
        Some(ServerPath::normalized(&format!("{}{rest}", to.0)))
    }

    /// The text a protocol sends.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ServerPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

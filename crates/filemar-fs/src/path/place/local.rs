//! A path the system can open: what the functions that hand a path to the OS take, so a virtual place, a server
//! path or a path inside an archive cannot reach them.

use super::rules::PlaceRules;
use super::value::Place;
use crate::path::PathCase;
use std::ffi::OsStr;
use std::ops::Deref;
use std::path::{Component, Path, PathBuf};

/// A path on this computer (a file or folder of the file system, also on a share), never a virtual place
/// (`::Trash`), a server path (`sftp://…`) or a path inside an archive. Made only from a local folder's place
/// ([`Place::local_folder`], [`Place::shell_folder`]), by joining plain names to one, by reading a
/// path's kind ([`LocalPath::of`]), with [`LocalPath::from_system`] for a path the system or a local copy hands
/// out, or with [`LocalPath::stored`] for one filemar wrote to its own files.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalPath(PathBuf);

impl LocalPath {
    /// A path the system hands out, which is on this computer by where it comes from: a temporary or extracted
    /// copy, the home or program folder, a system folder or drive, a folder dialog's answer, a path dragged in
    /// from another program, an entry of the trash or the tag store. Never a path typed or kept as a place's text.
    pub fn from_system(path: impl Into<PathBuf>) -> LocalPath {
        LocalPath(path.into())
    }

    /// `path` if it is on this computer: a local folder, or an item in one (an archive file itself is a local file;
    /// only what lies inside it is not). `None` for a virtual place, a server path, a path inside an archive and an
    /// empty path. No I/O.
    pub fn of(path: &Path, rules: &dyn PlaceRules) -> Option<LocalPath> {
        match Place::from_path(path, rules) {
            Ok(Place::Folder(local)) => return Some(local),
            // An archive file itself, if its folder is local.
            Ok(Place::Archive(_)) => {}
            // A server's root (`sftp://host/`) has the folder `sftp:`, which reads as local.
            _ => return None,
        }
        let (folder, name) = (path.parent()?, path.file_name()?);
        match Place::from_path(folder, rules) {
            Ok(Place::Folder(folder)) => Some(folder.join(name)),
            _ => None,
        }
    }

    /// A path filemar's own files hold (the session, the settings, the machine cache), that a setting from them
    /// makes for a program start on this computer (a custom command's working folder) or that another filemar
    /// process on this computer sent: on this computer by where it comes from, read exactly as it is written.
    pub fn stored(path: impl Into<PathBuf>) -> LocalPath {
        LocalPath(path.into())
    }

    /// Whether this path names the same item as `other` under `case` ([`PathCase::same_path`]).
    pub fn same(&self, other: &LocalPath, case: PathCase) -> bool {
        case.same_path(&self.0, &other.0)
    }

    /// Where this path is after `from` was renamed or moved to `to`; `None` when it is neither `from` nor below it.
    pub fn rebased(&self, from: &LocalPath, to: &LocalPath, case: PathCase) -> Option<LocalPath> {
        case.rebase(&self.0, from, to).map(LocalPath)
    }

    /// A path the place module has parsed as local.
    pub(super) fn parsed(path: PathBuf) -> LocalPath {
        LocalPath(path)
    }

    /// `part` below this path: an item's name, or names of folders below it (a search hit's folder). In debug
    /// builds `part` must be relative and without `..`, so the result stays below this path.
    pub fn join(&self, part: impl AsRef<Path>) -> LocalPath {
        let part = part.as_ref();
        debug_assert!(part.components().all(|c| matches!(c, Component::Normal(_))), "{part:?} is no plain name");
        LocalPath(self.0.join(part))
    }

    /// The folder this item lies in; `None` at a root.
    pub fn folder(&self) -> Option<LocalPath> {
        self.0.parent().map(|p| LocalPath(p.to_path_buf()))
    }

    pub fn as_path(&self) -> &Path {
        &self.0
    }

    pub fn into_path_buf(self) -> PathBuf {
        self.0
    }
}

impl Deref for LocalPath {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for LocalPath {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<OsStr> for LocalPath {
    fn as_ref(&self) -> &OsStr {
        self.0.as_os_str()
    }
}

/// The stored form: the path as text (a name that is no valid Unicode is written lossily, as everywhere else in
/// filemar's files).
impl serde::Serialize for LocalPath {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0.to_string_lossy())
    }
}

impl<'de> serde::Deserialize<'de> for LocalPath {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<LocalPath, D::Error> {
        String::deserialize(d).map(LocalPath::stored)
    }
}

impl From<LocalPath> for PathBuf {
    fn from(path: LocalPath) -> PathBuf {
        path.0
    }
}

//! The path of an item a file operation works on (a source, the target folder): on this computer or on a server,
//! read once where the operation is asked for, so the operation asks the kind instead of the text.

use super::RemotePath;
use super::{LocalPath, PlaceRules};
use crate::path::{PathCase, PathKey};
use std::borrow::Cow;
use std::ffi::OsStr;
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ItemPath {
    Local(LocalPath),
    Remote(RemotePath),
}

/// The comparison key of an item's path ([`ItemPath::key`]): two paths of one item have one key.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ItemKey {
    Local(PathKey),
    Remote(RemotePath),
}

impl ItemPath {
    /// `path` on this computer ([`LocalPath::of`]) or on a server; `None` for anything else (a virtual place, a path
    /// inside an archive, a server address that does not parse, an empty path). No I/O.
    pub fn of(path: &Path, rules: &dyn PlaceRules) -> Option<ItemPath> {
        match LocalPath::of(path, rules) {
            Some(local) => Some(ItemPath::Local(local)),
            None => RemotePath::parse(path).map(ItemPath::Remote),
        }
    }

    /// The path as filemar keeps it (a server path normalized: `sftp://host/a/b`).
    pub fn to_path_buf(&self) -> PathBuf {
        match self {
            ItemPath::Local(path) => path.to_path_buf(),
            ItemPath::Remote(at) => at.to_path(),
        }
    }

    /// [`ItemPath::to_path_buf`] without a copy of a local path.
    pub fn into_path_buf(self) -> PathBuf {
        match self {
            ItemPath::Local(path) => path.into_path_buf(),
            ItemPath::Remote(at) => at.to_path(),
        }
    }

    /// The folder the item lies in, on the same side (a server's root is `sftp://host/`).
    pub fn parent(&self) -> Option<ItemPath> {
        match self {
            ItemPath::Local(path) => path.folder().map(ItemPath::Local),
            ItemPath::Remote(at) => at.parent().map(ItemPath::Remote),
        }
    }

    /// The item's name (a server's root: its host).
    pub fn name(&self) -> Option<Cow<'_, str>> {
        match self {
            ItemPath::Local(path) => path.file_name().map(|n| n.to_string_lossy()),
            ItemPath::Remote(at) => Some(Cow::Borrowed(at.name())),
        }
    }

    /// The item's name as its folder lists it: a local item's file name (exact, also where it is no valid
    /// Unicode; a root has none), a server item's name (a server's root: its host).
    pub fn file_name(&self) -> Option<&OsStr> {
        match self {
            ItemPath::Local(path) => path.file_name(),
            ItemPath::Remote(at) => Some(OsStr::new(at.name())),
        }
    }

    /// The path's comparison key (a local path's under `case`).
    pub fn key(&self, case: PathCase) -> ItemKey {
        match self {
            ItemPath::Local(path) => ItemKey::Local(case.path_key(path)),
            ItemPath::Remote(at) => ItemKey::Remote(at.clone()),
        }
    }

    /// Whether this path names the same item as `other` (a local path under `case`).
    pub fn same(&self, other: &ItemPath, case: PathCase) -> bool {
        match (self, other) {
            (ItemPath::Local(a), ItemPath::Local(b)) => a.same(b, case),
            (ItemPath::Remote(a), ItemPath::Remote(b)) => a == b,
            (ItemPath::Local(_), ItemPath::Remote(_)) | (ItemPath::Remote(_), ItemPath::Local(_)) => false,
        }
    }

    /// Whether this path is `ancestor` or lies below it (on the same side; a local path under `case`).
    pub fn is_under(&self, ancestor: &ItemPath, case: PathCase) -> bool {
        match (self, ancestor) {
            (ItemPath::Local(path), ItemPath::Local(ancestor)) => case.is_under(path, ancestor),
            (ItemPath::Remote(path), ItemPath::Remote(ancestor)) => {
                path.server == ancestor.server && path.path.is_under(&ancestor.path)
            }
            (ItemPath::Local(_), ItemPath::Remote(_)) | (ItemPath::Remote(_), ItemPath::Local(_)) => false,
        }
    }

    /// Where this path is after `from` was renamed or moved to `to` (on the same side); `None` when it is neither
    /// `from` nor below it.
    pub fn rebased(&self, from: &ItemPath, to: &ItemPath, case: PathCase) -> Option<ItemPath> {
        match (self, from, to) {
            (ItemPath::Local(path), ItemPath::Local(from), ItemPath::Local(to)) => {
                path.rebased(from, to, case).map(ItemPath::Local)
            }
            (ItemPath::Remote(path), ItemPath::Remote(from), ItemPath::Remote(to)) => {
                path.rebased(from, to).map(ItemPath::Remote)
            }
            _ => None,
        }
    }

    pub fn is_local(&self) -> bool {
        matches!(self, ItemPath::Local(_))
    }

    /// The path on this computer, if it is one.
    pub fn local(&self) -> Option<&LocalPath> {
        match self {
            ItemPath::Local(path) => Some(path),
            ItemPath::Remote(_) => None,
        }
    }
}

impl fmt::Display for ItemPath {
    /// The path as filemar keeps it: a local path as it is (lossily where a name is no valid Unicode), a server
    /// path as its address (`sftp://host/a/b`).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ItemPath::Local(path) => write!(f, "{}", path.display()),
            ItemPath::Remote(at) => write!(f, "{at}"),
        }
    }
}

/// Why a stored text names no item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoItemPath;

impl fmt::Display for NoItemPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a path or server address")
    }
}

impl std::error::Error for NoItemPath {}

impl FromStr for ItemPath {
    type Err = NoItemPath;

    /// The text [`ItemPath`]'s `Display` writes, read back where filemar stored it: a server's address is a server
    /// path, any other text a path on this computer ([`LocalPath::stored`]). Empty text and a server's scheme
    /// without a valid address name nothing.
    fn from_str(text: &str) -> Result<ItemPath, NoItemPath> {
        if text.is_empty() {
            return Err(NoItemPath);
        }
        if super::remote_url::names_server(text) {
            return RemotePath::parse_str(text).map(ItemPath::Remote).ok_or(NoItemPath);
        }
        Ok(ItemPath::Local(LocalPath::stored(text)))
    }
}

impl serde::Serialize for ItemPath {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> serde::Deserialize<'de> for ItemPath {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<ItemPath, D::Error> {
        String::deserialize(d)?.parse().map_err(serde::de::Error::custom)
    }
}

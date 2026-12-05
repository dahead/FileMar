//! The path of an item a file operation works on (a source, the target folder): on this computer or on a server,
//! read once where the operation is asked for, so the operation asks the kind instead of the text.

use super::RemotePath;
use super::{LocalPath, PlaceRules};
use std::borrow::Cow;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemPath {
    Local(LocalPath),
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

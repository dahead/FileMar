//! Where an item lies, read once from its path: on this computer, on a server, or inside an archive file. What the
//! code that needs a file on this computer (opening, the preview, the properties, extracting before a copy) takes,
//! so it matches the kind once instead of asking the text again.

use super::{ArchiveLocation, ItemPath, LocalPath, Place, PlaceRules, RemotePath};
use std::borrow::Cow;
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ItemLocation {
    /// On this computer (also an archive file itself).
    Local(LocalPath),
    /// On a server.
    Remote(RemotePath),
    /// Inside an archive file (never its root: that is the archive file, a local item).
    InArchive(ArchiveLocation),
}

impl ItemLocation {
    /// Where the item at `path` lies; `None` for a virtual place, a server's share list, a server address that does
    /// not parse and an empty path. No I/O.
    pub fn of(path: &Path, rules: &dyn PlaceRules) -> Option<ItemLocation> {
        Place::from_path(path, rules).ok()?.into_item_location()
    }

    /// The path as filemar keeps it (a server path as its address, an archive item below its archive file).
    pub fn to_path_buf(&self) -> PathBuf {
        match self {
            ItemLocation::Local(path) => path.to_path_buf(),
            ItemLocation::Remote(at) => at.to_path(),
            ItemLocation::InArchive(at) => Place::Archive(at.clone()).to_path(),
        }
    }

    /// The item's name (a server's root: its host).
    pub fn name(&self) -> Cow<'_, str> {
        match self {
            ItemLocation::Local(path) => crate::path::name_of(path),
            ItemLocation::Remote(at) => Cow::Borrowed(at.name()),
            ItemLocation::InArchive(at) => Cow::Borrowed(at.inner.name().unwrap_or_default()),
        }
    }

    /// The folder the item lies in, as text (a server's root and a drive's root have none).
    pub fn folder_path(&self) -> Option<PathBuf> {
        match self {
            ItemLocation::Local(path) => path.folder().map(LocalPath::into_path_buf),
            ItemLocation::Remote(at) => at.parent().map(|p| p.to_path()),
            ItemLocation::InArchive(at) => {
                let inner = at.inner.parent()?;
                Some(Place::Archive(ArchiveLocation { inner, ..at.clone() }).to_path())
            }
        }
    }

    /// On a server: its items are read and written over the network.
    pub fn is_remote(&self) -> bool {
        matches!(self, ItemLocation::Remote(_))
    }

    /// The path on this computer, if it is one.
    pub fn local(&self) -> Option<&LocalPath> {
        match self {
            ItemLocation::Local(path) => Some(path),
            ItemLocation::Remote(_) | ItemLocation::InArchive(_) => None,
        }
    }

    /// The path a file operation works on: on this computer or on a server; `None` inside an archive (its items
    /// leave it as extracted copies).
    pub fn item_path(&self) -> Option<ItemPath> {
        match self {
            ItemLocation::Local(path) => Some(ItemPath::Local(path.clone())),
            ItemLocation::Remote(at) => Some(ItemPath::Remote(at.clone())),
            ItemLocation::InArchive(_) => None,
        }
    }
}

impl Place {
    /// Where the item this place names lies (a folder, or a file a place's child names): on this computer, on a
    /// server or inside an archive; `None` for a virtual place and a server's share list.
    pub fn into_item_location(self) -> Option<ItemLocation> {
        match self {
            Place::Folder(path) => Some(ItemLocation::Local(path)),
            Place::Remote(at) => Some(ItemLocation::Remote(at)),
            Place::Archive(at) if at.inner.is_root() => Some(ItemLocation::Local(at.file)),
            Place::Archive(at) => Some(ItemLocation::InArchive(at)),
            Place::ThisPc
            | Place::Trash
            | Place::Jobs
            | Place::Shares(_)
            | Place::Tag(_)
            | Place::SavedSearch(_)
            | Place::Compare(_) => None,
        }
    }
}

impl From<ItemPath> for ItemLocation {
    fn from(path: ItemPath) -> ItemLocation {
        match path {
            ItemPath::Local(path) => ItemLocation::Local(path),
            ItemPath::Remote(at) => ItemLocation::Remote(at),
        }
    }
}

impl fmt::Display for ItemLocation {
    /// The path as filemar keeps it ([`ItemLocation::to_path_buf`]), lossily where a name is no valid Unicode.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ItemLocation::Remote(at) => write!(f, "{at}"),
            ItemLocation::Local(_) | ItemLocation::InArchive(_) => write!(f, "{}", self.to_path_buf().display()),
        }
    }
}

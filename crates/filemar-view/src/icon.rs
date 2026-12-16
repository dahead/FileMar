//! An icon as the views paint it ([`Icon`]), and where an item lies, borrowed from its list ([`ItemAt`],
//! [`LocalItem`]): the icon cache's key is hashed from the pieces, and the item's path is built only when its icon or
//! thumbnail is not cached yet and has to be asked for. A thumbnail's key also holds what the file was like
//! ([`ThumbStamp`]). The subfolders of a folder that are places with an icon of their own ([`PlacesIn`]).

use filemar_fs::listing::FileItem;
use filemar_fs::path::{LocalPath, PathCase};
use filemar_fs::time::Timestamp;
use filemar_platform::PlaceIcon;
use gpui::RenderImage;
use std::ffi::{OsStr, OsString};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;

filemar_fs::serial_type!(
    /// The icon cache's requests for the items of one folder a list shows: dropped when the list shows other items,
    /// so the cache does not make icons nobody sees any more.
    pub IconGeneration
);

/// The subfolders of one folder that are places with an icon of their own (the home folder's Documents, a mount
/// point), by name. Usually empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlacesIn(Vec<(OsString, PlaceIcon)>);

impl PlacesIn {
    pub fn new(places: Vec<(OsString, PlaceIcon)>) -> PlacesIn {
        PlacesIn(places)
    }

    /// The icon of the subfolder `name`, with names compared as `case` says.
    pub fn icon_of(&self, name: &OsStr, case: PathCase) -> Option<PlaceIcon> {
        self.0.iter().find(|(n, _)| case.os_eq(n, name)).map(|(_, icon)| *icon)
    }
}

/// An image of the icon cache.
#[derive(Clone)]
pub struct Icon {
    pub image: Arc<RenderImage>,
    /// Size in pixels.
    pub width: u32,
    pub height: u32,
}

/// What a thumbnail is made from: the file's last write time and size, so a file that changed gets a new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ThumbStamp {
    modified: Option<Timestamp>,
    size: u64,
}

impl ThumbStamp {
    pub fn of(item: &FileItem) -> ThumbStamp {
        ThumbStamp { modified: item.modified, size: item.size }
    }

    /// The stamp of an item that gets a thumbnail where thumbnails are shown: a file whose content is here; `None`
    /// for a folder and for a file that lies only in the cloud (reading it would download it).
    pub fn for_thumbnail(item: &FileItem) -> Option<ThumbStamp> {
        item.is_readable_file().then(|| ThumbStamp::of(item))
    }
}

#[derive(Clone, Copy)]
pub enum ItemAt<'a> {
    /// `name` in `folder`.
    In(&'a Path, &'a OsStr),
    /// `name` in the folder `dir` below `root` (a search hit; `dir` is relative to `root`, empty for `root` itself).
    Below(&'a Path, &'a Path, &'a OsStr),
}

impl<'a> ItemAt<'a> {
    /// An item known by its full path (the trash, tag and compare views): the same key as in its folder's view.
    pub fn of(path: &'a Path) -> Self {
        match (path.parent(), path.file_name()) {
            (Some(folder), Some(name)) => ItemAt::In(folder, name),
            // A root has no name: an empty folder joined with it gives it back.
            _ => ItemAt::In(Path::new(""), path.as_os_str()),
        }
    }

    /// The item's path (one allocation of the right size).
    pub fn path(&self) -> PathBuf {
        match *self {
            ItemAt::In(folder, name) => folder.join(name),
            ItemAt::Below(root, dir, name) => {
                let mut path = PathBuf::with_capacity(root.as_os_str().len() + dir.as_os_str().len() + name.len() + 2);
                path.push(root);
                if !dir.as_os_str().is_empty() {
                    path.push(dir);
                }
                path.push(name);
                path
            }
        }
    }
}

/// The folder's components, then the name: a search hit (`Below(root, dir, name)`: the components of `root`, then
/// those of `dir`) has the key of the same file in its folder's view (`In(root/dir, name)`) without the joined path.
impl Hash for ItemAt<'_> {
    fn hash<H: Hasher>(&self, h: &mut H) {
        let (folder, dir, name) = match *self {
            ItemAt::In(folder, name) => (folder, Path::new(""), name),
            ItemAt::Below(root, dir, name) => (root, dir, name),
        };
        for c in folder.components().chain(dir.components()) {
            c.as_os_str().hash(h);
        }
        name.hash(h);
    }
}

/// An item on this computer, whose own icon or thumbnail the system can read: where it lies, borrowed from a local
/// folder (or the item's own path) of its list.
#[derive(Clone, Copy)]
pub enum LocalItem<'a> {
    /// The item's own path (the trash, tag and compare views).
    At(&'a LocalPath),
    /// `name` in `folder`.
    In(&'a LocalPath, &'a OsStr),
    /// `name` in the folder `dir` below `root` (a search hit; `dir` is relative to `root`, empty for `root` itself).
    Below(&'a LocalPath, &'a Path, &'a OsStr),
}

impl<'a> LocalItem<'a> {
    /// Where the item lies, for the cache key: the same key as the item's [`ItemAt`] in its list.
    pub fn at(self) -> ItemAt<'a> {
        match self {
            LocalItem::At(path) => ItemAt::of(path),
            LocalItem::In(folder, name) => ItemAt::In(folder, name),
            LocalItem::Below(root, dir, name) => ItemAt::Below(root, dir, name),
        }
    }

    /// The item's path.
    pub fn path(self) -> LocalPath {
        match self {
            LocalItem::At(path) => path.clone(),
            LocalItem::In(folder, name) => folder.join(name),
            LocalItem::Below(root, dir, name) if dir.as_os_str().is_empty() => root.join(name),
            LocalItem::Below(root, dir, name) => root.join(dir.join(name)),
        }
    }
}

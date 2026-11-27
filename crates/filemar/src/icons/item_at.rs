//! Where an item lies, borrowed from its list: the cache key is hashed from the pieces, and the item's path is built
//! only when its icon or thumbnail is not cached yet and has to be asked for.

use std::ffi::OsStr;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy)]
pub enum ItemAt<'a> {
    /// `name` in `folder`.
    In(&'a Path, &'a OsStr),
    /// `name` in the folder `dir` below `root` (a search hit; `dir` "" is `root` itself).
    Below(&'a Path, &'a str, &'a OsStr),
}

impl<'a> ItemAt<'a> {
    /// No item: the key of an icon that does not depend on a path (its path is empty).
    pub fn nowhere() -> Self {
        ItemAt::In(Path::new(""), OsStr::new(""))
    }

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
                let mut path = PathBuf::with_capacity(root.as_os_str().len() + dir.len() + name.len() + 2);
                path.push(root);
                if !dir.is_empty() {
                    path.push(dir);
                }
                path.push(name);
                path
            }
        }
    }
}

impl Hash for ItemAt<'_> {
    fn hash<H: Hasher>(&self, h: &mut H) {
        match *self {
            ItemAt::In(folder, name) | ItemAt::Below(folder, "", name) => (folder, name).hash(h),
            // Keyed apart from the same file in its folder's view: that key needs the joined folder.
            ItemAt::Below(root, dir, name) => (root, dir, name).hash(h),
        }
    }
}

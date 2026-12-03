//! A file or folder named by its path, with what it is ([`Item`]): what a selection, a drag, the shelf, a preview
//! or a program start hands on. And the name a path shows ([`name_of`]), the one rule for it.

use super::naming::NameShape;
use crate::listing::{FileType, ItemKind};
use std::borrow::Cow;
use std::path::{Component, Path, PathBuf, Prefix};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub path: PathBuf,
    pub kind: ItemKind,
}

impl Item {
    pub fn new(path: impl Into<PathBuf>, kind: ItemKind) -> Item {
        Item { path: path.into(), kind }
    }

    /// The folder at `path`.
    pub fn folder(path: impl Into<PathBuf>) -> Item {
        Item::new(path, ItemKind::Folder)
    }

    /// A folder or a link to one.
    pub fn is_folder(&self) -> bool {
        self.kind.is_folder()
    }

    /// The item's name ([`name_of`]).
    pub fn name(&self) -> Cow<'_, str> {
        name_of(&self.path)
    }

    /// Whether the name has an extension to keep apart.
    pub fn name_shape(&self) -> NameShape {
        NameShape::of(self.kind)
    }

    /// The type the system names and draws an icon for.
    pub fn file_type(&self) -> FileType {
        FileType::of_path(self.kind, &self.path)
    }
}

/// The name `path` shows: its last part; a share's root (`\\server\share`) by its share, any other root (`/`, `C:\`)
/// by the whole path. A server path's root (`sftp://host/`) is named by its host.
pub fn name_of(path: &Path) -> Cow<'_, str> {
    if let Some(name) = path.file_name() {
        return name.to_string_lossy();
    }
    match path.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::UNC(_, share) | Prefix::VerbatimUNC(_, share) => share.to_string_lossy(),
            _ => path.to_string_lossy(),
        },
        _ => path.to_string_lossy(),
    }
}

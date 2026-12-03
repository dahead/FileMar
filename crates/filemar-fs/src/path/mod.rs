//! Paths and names: how paths compare on this system ([`PathCase`]), valid and free names ([`NameRules`],
//! [`NameShape`], [`unique_name`]), an item by its path and kind ([`Item`]), and the place a list or tab shows, parsed once from its text ([`Place`], [`LocalPath`],
//! [`ItemPath`], [`RemotePath`]).

mod item;
mod naming;
mod paths;
mod place;

pub use item::{Item, name_of};
pub use naming::{CopyMark, NameParts, NameProblem, NameRules, NameShape, free_name, rename_selection, unique_name};
pub use paths::{PathCase, normalize, trim_trailing_separator};
pub use place::{
    ArchiveFormat, ItemPath, LocalPath, Place, PlaceKind, PlaceRules, Protocol, RemotePath, Rules, Server, is_remote,
};

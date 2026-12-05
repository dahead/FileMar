//! Paths and names: how paths compare on this system ([`PathCase`], [`PathKey`]), one checked path part
//! ([`FileName`]), valid and free names ([`NameRules`], [`NameShape`], [`unique_name`]), an item by its path and kind
//! ([`Item`]), and the place a list or tab shows, parsed once from its text ([`Place`], [`LocalPath`], [`ItemPath`],
//! [`RemotePath`], [`ArchivePath`]).

mod file_name;
mod item;
mod naming;
mod paths;
mod place;

pub use file_name::FileName;
pub use item::{Item, name_of};
pub use naming::{CopyMark, NameParts, NameProblem, NameRules, NameShape, free_name, rename_selection, unique_name};
pub use paths::{PathCase, PathKey, normalize, trim_trailing_separator};
pub use place::{
    ArchiveFormat, ArchivePath, HostName, ItemPath, LocalPath, Place, PlaceKind, PlaceRules, Protocol, RemotePath,
    Rules, Scheme, Server, ServerPath, ServerScheme, UserName, is_remote,
};

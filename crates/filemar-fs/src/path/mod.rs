//! Paths and names: how paths compare on this system ([`PathCase`], [`PathKey`]), one checked path part
//! ([`FileName`]), the volumes paths lie on ([`MountPoints`]), valid and free names ([`NameRules`], [`NameShape`],
//! [`unique_name`]), an item by its path and kind ([`Item`]), the place a list or tab shows ([`Place`], [`LocalPath`], [`ItemPath`], [`ItemLocation`], [`RemotePath`],
//! [`ArchivePath`]), and the roots of Windows paths ([`DriveLetter`], [`UncPath`]).

mod drive;
mod file_name;
mod item;
mod mounts;
mod naming;
mod paths;
mod place;

pub use drive::{DriveLetter, UncPath};
pub use file_name::FileName;
pub use item::{Item, name_of};
pub use mounts::MountPoints;
pub use naming::{
    CopyMark, FOREIGN_COPY_PREFIXES, FOREIGN_COPY_WORDS, NameParts, NameProblem, NameRules, NameShape, free_name,
    rename_selection, unique_name,
};
pub use paths::{PathCase, PathKey, normalize, trim_trailing_separator};
pub use place::{
    ArchiveFile, ArchiveFormat, ArchiveLocation, ArchivePath, Connector, FolderFormat, HostName, ItemAccess, ItemKey,
    ItemLocation, ItemPath, LocalPath, NestedArchive, NoItemPath, Place, PlaceError, PlaceRules, Protocol, RemotePath,
    Rules, Scheme, SearchView, Server, ServerName, ServerPath, ServerScheme, TarCompression, UserName,
};

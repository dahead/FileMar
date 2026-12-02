//! Paths and names: how paths compare on this system ([`PathCase`]), valid and free names ([`NameRules`],
//! [`unique_name`]), and the place a list or tab shows, parsed once from its text ([`Place`], [`LocalPath`],
//! [`ItemPath`], [`RemotePath`]).

mod naming;
mod paths;
mod place;

pub(crate) use naming::split_name;
pub use naming::{CopyMark, NameProblem, NameRules, free_name, rename_selection, unique_name};
pub use paths::{PathCase, normalize, trim_trailing_separator};
pub use place::{
    ArchiveFormat, ItemPath, LocalPath, Place, PlaceKind, PlaceRules, Protocol, RemotePath, Rules, Server, is_remote,
};

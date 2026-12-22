//! filemar's file system domain: places and paths, listings (reading, sorting, filtering), the virtual file system
//! over local folders and servers, file operations (copy, move, delete, trash), archives, comparing, renaming,
//! searching, disk usage, folder trees, calendar days and the tags of an item, with the ports the platform and
//! remote crates implement (`DirReader`, `Files`, `Trash`, `PlaceRules`, `RemoteFs`). No UI, no application model
//! (settings, session, the tag list) and no platform-specific code. Each top-level module is a context: a facade
//! that re-exports its API, its children private.

pub mod archive;
pub mod cache_folder;
pub mod compare;
pub mod control;
pub mod day;
pub mod ids;
pub mod listing;
pub mod new_item;
pub mod path;
pub mod rename;
pub mod search;
pub mod server;
pub mod stamp;
pub mod tags;
pub mod time;
pub mod transfer;
pub mod tree;
pub mod usage;
pub mod vfs;

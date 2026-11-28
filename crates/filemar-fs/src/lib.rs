//! filemar's file system domain: places and paths, listings (reading, sorting, filtering), the virtual file system
//! over local folders and servers, file operations (copy, move, delete, trash), archives, comparing, renaming,
//! searching and disk usage, with the ports the platform and remote crates implement (`DirReader`, `Files`,
//! `Trash`, `PlaceRules`, `RemoteFs`). No UI, no application model (settings, session) and no platform-specific
//! code.

pub mod archive;
pub mod compare;
pub mod compare_files;
pub mod control;
pub mod datetime;
pub mod dir_reader;
pub mod disk_usage;
pub mod file_ops;
pub mod folder_sizes;
pub mod hash;
pub mod ids;
pub mod job_queue;
pub mod listing;
pub mod media;
pub mod naming;
pub mod paths;
pub mod place;
pub mod remote;
pub mod rename;
pub mod saved_search;
pub mod search;
pub mod stack;
pub mod vfs;

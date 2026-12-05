//! One file system interface for copying, moving and deleting ([`Vfs`]): this computer ([`LocalFs`], paths are
//! [`LocalPath`](crate::path::LocalPath)s) and a server ([`RemoteVfs`](crate::server::RemoteVfs), paths are
//! [`ServerPath`](crate::path::ServerPath)s). Each file system has its own path type, so a path of one never reaches
//! another; the transfer engine pairs the file systems of a source and its target. Links are never followed, except
//! where a method says so.

mod copy;
mod entry;
mod files;
mod local;
mod port;

pub use copy::{Tick, copy_data};
pub(crate) use copy::{remove_entry, temp_name, temp_sibling};
pub use entry::{Entry, EntryKind};
pub use files::{FileIdentity, Files};
pub use local::LocalFs;
pub use port::{FolderReads, Vfs, VfsPath, VfsWriter};

//! One file system interface for copying, moving and deleting: this computer ([`LocalFs`]) and a server
//! ([`RemoteVfs`](crate::remote::vfs::RemoteVfs)). Paths are `&Path` in filemar's own text form, read by the file
//! system they belong to: a local path byte for byte, a server path as `sftp://user@host:port/a/b`; the transfer
//! engine picks the file system of a path. Links are never followed, except where a method says so.

mod copy;
mod entry;
mod files;
mod local;

pub use copy::{Tick, copy_data};
pub(crate) use copy::{remove_entry, temp_name, temp_sibling};
pub use entry::{Entry, EntryKind};
pub use files::{FileIdentity, Files};
pub use local::LocalFs;
pub use local::{Vfs, VfsWriter};

/// Both are one file system (one instance per file system and operation).
pub fn same_fs(a: &dyn Vfs, b: &dyn Vfs) -> bool {
    std::ptr::addr_eq(a as *const dyn Vfs, b as *const dyn Vfs)
}

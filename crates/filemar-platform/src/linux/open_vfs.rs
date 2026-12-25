//! The sync state of files in a folder that a sync client keeps with OpenVFS (Nextcloud, OpenCloud), read from the
//! attribute on each file. A file is never opened for it: opening one that is only online downloads it.

use filemar_core::cloud::{OPEN_VFS_DATA, OPEN_VFS_REGISTRATION, open_vfs_state};
use filemar_fs::listing::CloudState;
use rustix::fd::{AsFd, AsRawFd, BorrowedFd};
use rustix::fs::{fgetxattr, lgetxattr};
use std::ffi::{CStr, OsStr};
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

/// Room for the attribute's value: two short ids, a size and two numbers.
const VALUE_BYTES: usize = 1024;

/// An open folder OpenVFS keeps.
pub(super) struct OpenVfsFolder<'a> {
    folder: BorrowedFd<'a>,
}

impl<'a> OpenVfsFolder<'a> {
    /// `folder` if OpenVFS keeps it. The one question every other folder costs a read as well.
    pub(super) fn of(folder: &'a impl AsFd) -> Option<OpenVfsFolder<'a>> {
        let folder = folder.as_fd();
        let has = |attribute| fgetxattr(folder, attribute, &mut [0u8; VALUE_BYTES][..]).is_ok();
        (has(OPEN_VFS_DATA) || has(OPEN_VFS_REGISTRATION)).then_some(OpenVfsFolder { folder })
    }

    /// Where the content of the file `name` is; `None` if OpenVFS says nothing about it.
    pub(super) fn state(&self, name: &CStr) -> Option<CloudState> {
        // Linux has no call for an attribute of an entry of an open folder before 6.13; this path leads there.
        let mut path = PathBuf::from(format!("/proc/self/fd/{}", self.folder.as_raw_fd()));
        path.push(OsStr::from_bytes(name.to_bytes()));
        let mut value = [0u8; VALUE_BYTES];
        let len = lgetxattr(&path, OPEN_VFS_DATA, &mut value[..]).ok()?;
        open_vfs_state(&value[..len])
    }
}

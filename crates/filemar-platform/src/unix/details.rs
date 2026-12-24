//! File details for the properties dialog: owner, group and permission bits. The names of users and groups are the
//! system's to look up ([`Accounts`]).

use crate::types::FileDetails;
use filemar_fs::listing::{Owner, UnixMode};
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;

/// The system's users and groups.
pub(crate) trait Accounts {
    fn user(&self, uid: u32) -> Owner;
    fn group(&self, gid: u32) -> Owner;
}

/// Details of `path`; for a symbolic link those of its target (a link's own mode is always 0777 and changing
/// the mode changes the target's). A link whose target is missing has none.
pub(crate) fn file_details(path: &Path, accounts: &impl Accounts) -> FileDetails {
    let Ok(meta) = std::fs::metadata(path) else { return FileDetails::default() };
    FileDetails {
        owner: Some(accounts.user(meta.uid())),
        group: Some(accounts.group(meta.gid())),
        mode: Some(UnixMode::from_bits(meta.mode())),
        ..Default::default()
    }
}

pub(crate) fn set_permissions(path: &Path, mode: UnixMode) -> io::Result<()> {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode.bits()))
}

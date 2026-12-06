//! File details for the properties dialog: owner, group and permission bits. User and group names come from
//! `/etc/passwd` and `/etc/group`; accounts only known to a directory service show their number.

use crate::types::FileDetails;
use filemar_fs::listing::{Owner, UnixMode};
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;

/// Details of `path`; for a symbolic link those of its target (a link's own mode is always 0777 and changing
/// the mode changes the target's). A link whose target is missing has none.
pub(super) fn file_details(path: &Path) -> FileDetails {
    let Ok(meta) = std::fs::metadata(path) else { return FileDetails::default() };
    FileDetails {
        owner: Some(owner_of("/etc/passwd", meta.uid())),
        group: Some(owner_of("/etc/group", meta.gid())),
        mode: Some(UnixMode::from_bits(meta.mode())),
        ..Default::default()
    }
}

pub(super) fn set_permissions(path: &Path, mode: UnixMode) -> io::Result<()> {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode.bits()))
}

/// The user or group `id` by its name in a passwd/group style file (`name:x:id:…`), or by number.
fn owner_of(file: &str, id: u32) -> Owner {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    find_name(&text, id).map_or(Owner::Id(id), |name| Owner::Name(name.to_owned()))
}

fn find_name(text: &str, id: u32) -> Option<&str> {
    text.lines().find_map(|line| {
        let mut fields = line.split(':');
        let name = fields.next()?;
        let wanted = fields.nth(1)?.parse::<u32>().ok()?;
        (wanted == id).then_some(name)
    })
}

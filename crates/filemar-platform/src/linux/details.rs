//! File details for the properties dialog: owner, group and permission bits. User and group names come from
//! `/etc/passwd` and `/etc/group`; accounts only known to a directory service show their number.

use crate::FileDetails;
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;

/// Details of `path`; for a symbolic link those of its target (a link's own mode is always 0777 and changing
/// the mode changes the target's). A link whose target is missing has none.
pub fn file_details(path: &Path) -> FileDetails {
    let Ok(meta) = std::fs::metadata(path) else { return FileDetails::default() };
    FileDetails {
        owner: Some(name_of("/etc/passwd", meta.uid())),
        group: Some(name_of("/etc/group", meta.gid())),
        mode: Some(meta.mode() & 0o7777),
        ..Default::default()
    }
}

pub fn set_permissions(path: &Path, mode: u32) -> io::Result<()> {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode & 0o7777))
}

/// The name for `id` in a passwd/group style file (`name:x:id:…`), or the number.
fn name_of(file: &str, id: u32) -> String {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    find_name(&text, id).map_or_else(|| id.to_string(), str::to_owned)
}

fn find_name(text: &str, id: u32) -> Option<&str> {
    text.lines().find_map(|line| {
        let mut fields = line.split(':');
        let name = fields.next()?;
        let wanted = fields.nth(1)?.parse::<u32>().ok()?;
        (wanted == id).then_some(name)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_passwd_lines() {
        let passwd = "root:x:0:0:root:/root:/bin/bash\n# comment\ndh:x:1000:1000::/home/dh:/bin/zsh\n";
        assert_eq!(find_name(passwd, 1000), Some("dh"));
        assert_eq!(find_name(passwd, 0), Some("root"));
        assert_eq!(find_name(passwd, 7), None);
    }

    #[test]
    fn details_of_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("x");
        std::fs::write(&file, b"x").unwrap();
        set_permissions(&file, 0o640).unwrap();
        let details = file_details(&file);
        assert_eq!(details.mode, Some(0o640));
        assert!(details.owner.is_some());
    }

    /// The dialog showed the link's own mode (0777) while a change went to the target.
    #[test]
    fn a_link_shows_the_mode_its_change_reaches() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("target");
        std::fs::write(&file, b"x").unwrap();
        set_permissions(&file, 0o600).unwrap();
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert_eq!(file_details(&link).mode, Some(0o600));
        set_permissions(&link, 0o640).unwrap();
        assert_eq!(file_details(&link).mode, Some(0o640));
        assert_eq!(file_details(&file).mode, Some(0o640));
        std::fs::remove_file(&file).unwrap();
        assert_eq!(file_details(&link).mode, None, "a dangling link has no mode to change");
    }
}

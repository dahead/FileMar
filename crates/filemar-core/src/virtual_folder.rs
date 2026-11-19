//! Folders that are not folders on disk: "This PC" (the drives, `::ThisPC`), the recycle bin / trash
//! (`::Trash`, listed by the file list itself; its items carry their real paths) and a server's share list
//! (`\\server`). The platform's [`crate::dir_reader::DirReader`] lists This PC and share lists; their items are
//! named so that `folder.join(name)` is the item's real path (a drive root is absolute, so it replaces
//! `::ThisPC`; a share name below `\\server` gives `\\server\share`). Nothing can be created, renamed or pasted in
//! them. The jobs view (`::Jobs`) is a tab's path too, but shows the file operations instead of a folder.

use std::path::Path;

/// The path of "This PC".
pub const THIS_PC: &str = "::ThisPC";

/// The path of the recycle bin / trash.
pub const TRASH: &str = "::Trash";

/// Whether `path` is the recycle bin / trash.
pub fn is_trash(path: &Path) -> bool {
    path.as_os_str() == TRASH
}

/// Prefix of a volume that is not mounted (`::Mount:/dev/sdb1`): a navigation pane entry that mounts it.
pub const MOUNT_PREFIX: &str = "::Mount:";

/// The device of a not mounted volume's entry ([`MOUNT_PREFIX`]).
pub fn mount_device(path: &Path) -> Option<&str> {
    path.to_str()?.strip_prefix(MOUNT_PREFIX)
}

/// Prefix of a remembered server that is not connected (`::Server:smb://nas/data`): a navigation pane entry that
/// connects it.
pub const SERVER_PREFIX: &str = "::Server:";

/// The address of a remembered server's entry ([`SERVER_PREFIX`]).
pub fn remembered_server(path: &Path) -> Option<&str> {
    path.to_str()?.strip_prefix(SERVER_PREFIX)
}

/// Whether `path` is "This PC".
pub fn is_this_pc(path: &Path) -> bool {
    path.as_os_str() == THIS_PC
}

/// The server of a share list path (`\\server` or `\\server\`, also with forward slashes), else `None`.
pub fn server_root(path: &Path) -> Option<&str> {
    let s = path.to_str()?;
    let rest = s.strip_prefix(r"\\").or_else(|| s.strip_prefix("//"))?;
    let server = rest.trim_end_matches(['\\', '/']);
    let valid = !server.is_empty() && !server.contains(['\\', '/']) && !server.starts_with(['?', '.']);
    valid.then_some(server)
}

/// Prefix of the view of all items carrying a tag (`::Tag:Red`), found through the tag index.
pub const TAG_PREFIX: &str = "::Tag:";

/// The tag a tag view shows (`::Tag:Red` → `Red`).
pub fn tag_name(path: &Path) -> Option<&str> {
    path.to_str()?.strip_prefix(TAG_PREFIX).filter(|n| !n.is_empty())
}

/// The path of the view of all items carrying the tag `name`.
pub fn tag_path(name: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(format!("{TAG_PREFIX}{name}"))
}

/// Prefix of the result of a comparison of files (`::Compare:12`, the job's id), kept in memory with the job.
pub const COMPARE_PREFIX: &str = "::Compare:";

/// The job whose result a compare view shows (`::Compare:12` → 12).
pub fn compare_job(path: &Path) -> Option<u64> {
    path.to_str()?.strip_prefix(COMPARE_PREFIX)?.parse().ok()
}

/// The path of the result of compare job `id`.
pub fn compare_path(id: u64) -> std::path::PathBuf {
    std::path::PathBuf::from(format!("{COMPARE_PREFIX}{id}"))
}

/// The path of the jobs view: every file operation of the process (a tab without a file list).
pub const JOBS: &str = "::Jobs";

/// Whether `path` is the jobs view.
pub fn is_jobs(path: &Path) -> bool {
    path.as_os_str() == JOBS
}

/// Whether `path` is a virtual folder (read-only, not watched, no folder sizes).
pub fn is_virtual(path: &Path) -> bool {
    is_this_pc(path)
        || is_trash(path)
        || is_jobs(path)
        || mount_device(path).is_some()
        || remembered_server(path).is_some()
        || server_root(path).is_some()
        || tag_name(path).is_some()
        || compare_job(path).is_some()
}

/// The folder "Up" leads to: the parent folder (on a server up to its root); from a share its server's share list; from a drive root or the
/// file system root "This PC" (with `drives_in_this_pc`); none from "This PC" itself or a share list.
pub fn parent(path: &Path, drives_in_this_pc: bool) -> Option<std::path::PathBuf> {
    if crate::remote::is_remote(path) {
        return crate::remote::RemotePath::parse(path)?.parent().map(|p| p.to_path());
    }
    if is_virtual(path) {
        return None;
    }
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => Some(parent.to_path_buf()),
        // `\\server\share` has no parent in std: its server lists the shares.
        _ if share_server(path).is_some() => share_server(path).map(|s| std::path::PathBuf::from(format!(r"\\{s}"))),
        _ if drives_in_this_pc => Some(THIS_PC.into()),
        _ => None,
    }
}

/// The server of a share root (`\\server\share`).
fn share_server(path: &Path) -> Option<&str> {
    let s = path.to_str()?;
    let rest = s.strip_prefix(r"\\").or_else(|| s.strip_prefix("//"))?;
    let mut parts = rest.trim_end_matches(['\\', '/']).split(['\\', '/']);
    let (server, share) = (parts.next()?, parts.next()?);
    (parts.next().is_none() && !server.is_empty() && !share.is_empty() && !server.starts_with(['?', '.']))
        .then_some(server)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn this_pc_is_recognized() {
        assert!(is_this_pc(Path::new("::ThisPC")));
    }

    #[test]
    fn a_drive_root_joined_to_this_pc_is_the_drive() {
        let root = if cfg!(windows) { r"C:\" } else { "/mnt/data" };
        assert_eq!(Path::new(THIS_PC).join(root), PathBuf::from(root));
    }

    #[test]
    fn server_roots_are_recognized() {
        assert_eq!(server_root(Path::new(r"\\nas\")), Some("nas"));
    }

    #[test]
    fn a_share_is_no_server_root() {
        assert_eq!(server_root(Path::new(r"\\nas\data")), None);
    }

    #[test]
    fn long_path_prefixes_are_no_server_root() {
        assert_eq!(server_root(Path::new(r"\\?\C:")), None);
    }

    #[test]
    fn a_share_goes_up_to_its_server() {
        assert_eq!(parent(Path::new(r"\\nas\data"), true), Some(PathBuf::from(r"\\nas")));
    }

    #[test]
    fn a_volume_entry_names_its_device() {
        assert_eq!(mount_device(Path::new("::Mount:/dev/sdb1")), Some("/dev/sdb1"));
    }

    #[test]
    fn the_trash_is_virtual_without_parent() {
        assert_eq!(parent(Path::new(TRASH), true), None);
    }

    #[test]
    fn a_server_folder_goes_up_to_the_server_root() {
        assert_eq!(parent(Path::new("sftp://h/a"), true), Some(PathBuf::from("sftp://h/")));
        assert_eq!(parent(Path::new("sftp://h/"), true), None);
    }

    #[test]
    fn this_pc_has_no_parent() {
        assert_eq!(parent(Path::new(THIS_PC), true), None);
    }

    #[test]
    fn a_root_goes_up_to_this_pc_when_drives_live_there() {
        assert_eq!(parent(Path::new("/"), true), Some(PathBuf::from(THIS_PC)));
    }
}

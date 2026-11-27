//! The text forms of the virtual places, as they travel in paths: "This PC" (`::ThisPC`), the recycle bin / trash
//! (`::Trash`), a tag's items (`::Tag:Red`), a saved search's results (`::Search:Photos`), a comparison's result
//! (`::Compare:12`), the jobs view (`::Jobs`), a server's share list (`\\server`) and the navigation pane's entries
//! (`::Mount:`, `::Server:`). Only the place module reads and writes them.

use std::path::Path;

/// The path of "This PC".
pub(super) const THIS_PC: &str = "::ThisPC";

/// The path of the recycle bin / trash.
pub(super) const TRASH: &str = "::Trash";

/// Whether `path` is the recycle bin / trash.
pub(super) fn is_trash(path: &Path) -> bool {
    path.as_os_str() == TRASH
}

/// Prefix of a volume that is not mounted (`::Mount:/dev/sdb1`): a navigation pane entry that mounts it.
pub const MOUNT_PREFIX: &str = "::Mount:";

/// The device of a not mounted volume's entry ([`MOUNT_PREFIX`]).
pub(super) fn mount_device(path: &Path) -> Option<&str> {
    path.to_str()?.strip_prefix(MOUNT_PREFIX)
}

/// Prefix of a remembered server that is not connected (`::Server:smb://nas/data`): a navigation pane entry that
/// connects it.
pub const SERVER_PREFIX: &str = "::Server:";

/// The address of a remembered server's entry ([`SERVER_PREFIX`]).
pub(super) fn remembered_server(path: &Path) -> Option<&str> {
    path.to_str()?.strip_prefix(SERVER_PREFIX)
}

/// Whether `path` is "This PC".
pub(super) fn is_this_pc(path: &Path) -> bool {
    path.as_os_str() == THIS_PC
}

/// The server of a share list path (`\\server` or `\\server\`, also with forward slashes), else `None`.
pub(super) fn server_root(path: &Path) -> Option<&str> {
    let s = path.to_str()?;
    let rest = s.strip_prefix(r"\\").or_else(|| s.strip_prefix("//"))?;
    let server = rest.trim_end_matches(['\\', '/']);
    let valid = !server.is_empty() && !server.contains(['\\', '/']) && !server.starts_with(['?', '.']);
    valid.then_some(server)
}

/// Prefix of the view of all items carrying a tag (`::Tag:Red`), found through the tag index.
pub(super) const TAG_PREFIX: &str = "::Tag:";

/// The tag a tag view shows (`::Tag:Red` → `Red`).
pub(super) fn tag_name(path: &Path) -> Option<&str> {
    path.to_str()?.strip_prefix(TAG_PREFIX).filter(|n| !n.is_empty())
}

/// The path of the view of all items carrying the tag `name`.
pub(super) fn tag_path(name: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(format!("{TAG_PREFIX}{name}"))
}

/// Prefix of a saved search's results (`::Search:Photos`, by the search's name), searched again when shown.
pub(super) const SEARCH_PREFIX: &str = "::Search:";

/// The saved search a search view shows (`::Search:Photos` → `Photos`).
pub(super) fn search_name(path: &Path) -> Option<&str> {
    path.to_str()?.strip_prefix(SEARCH_PREFIX).filter(|n| !n.is_empty())
}

/// The path of the results of the saved search `name`.
pub(super) fn search_path(name: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(format!("{SEARCH_PREFIX}{name}"))
}

/// Prefix of the result of a comparison of files (`::Compare:12`, the job's id), kept in memory with the job.
pub(super) const COMPARE_PREFIX: &str = "::Compare:";

/// The job whose result a compare view shows (`::Compare:12` → 12).
pub(super) fn compare_job(path: &Path) -> Option<u64> {
    path.to_str()?.strip_prefix(COMPARE_PREFIX)?.parse().ok()
}

/// The path of the result of compare job `id`.
pub(super) fn compare_path(id: u64) -> std::path::PathBuf {
    std::path::PathBuf::from(format!("{COMPARE_PREFIX}{id}"))
}

/// The path of the jobs view: every file operation of the process (a tab without a file list).
pub(super) const JOBS: &str = "::Jobs";

/// Whether `path` is the jobs view.
pub(super) fn is_jobs(path: &Path) -> bool {
    path.as_os_str() == JOBS
}

/// The folder "Up" leads to from a path on this computer (also a share): the parent folder; from a share its
/// server's share list; from a drive root or the file system root "This PC" (with `drives_in_this_pc`).
pub(super) fn local_parent(path: &Path, drives_in_this_pc: bool) -> Option<std::path::PathBuf> {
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

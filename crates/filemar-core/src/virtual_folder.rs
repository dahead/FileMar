//! Folders that are not folders on disk: "This PC" (the drives, `::ThisPC`), the recycle bin / trash
//! (`::Trash`, listed by the file list itself; its items carry their real paths) and a server's share list
//! (`\\server`) and plugins' virtual folders (`::Plugin:<plugin>/<folder>[/<argument>]`, listed by the plugin; their
//! items carry their real paths). The platform's [`crate::dir_reader::DirReader`] lists This PC and share lists; their items are
//! named so that `folder.join(name)` is the item's real path (a drive root is absolute, so it replaces
//! `::ThisPC`; a share name below `\\server` gives `\\server\share`). Nothing can be created, renamed or pasted in
//! them.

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

/// Prefix of a plugin's virtual folder (`::Plugin:tags/tag/Red`).
pub const PLUGIN_PREFIX: &str = "::Plugin:";

/// Prefix of a level of a plugin's virtual file system (API 0.9, [`crate::chain`]): `::Vfs:sftp/remote/home`.
pub const VFS_PREFIX: &str = "::Vfs:";

/// The parts of a plugin's virtual folder path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PluginFolder<'a> {
    pub plugin: &'a str,
    pub folder: &'a str,
    /// Everything after the folder id and `/`; may be empty. For a virtual file system the escaped chain of
    /// segments ([`crate::chain::segments`]).
    pub argument: &'a str,
    /// A level of a virtual file system ([`VFS_PREFIX`]); else a folder of API 0.4–0.8 with a plain argument.
    pub chain: bool,
}

/// The plugin, folder id and argument of a plugin's virtual folder path (either kind).
pub fn plugin_folder(path: &Path) -> Option<PluginFolder<'_>> {
    let s = path.to_str()?;
    let (rest, chain) = match s.strip_prefix(PLUGIN_PREFIX) {
        Some(rest) => (rest, false),
        None => (s.strip_prefix(VFS_PREFIX)?, true),
    };
    let (plugin, rest) = rest.split_once('/')?;
    let (folder, argument) = rest.split_once(['/', '\\']).unwrap_or((rest, ""));
    (!plugin.is_empty() && !folder.is_empty()).then_some(PluginFolder { plugin, folder, argument, chain })
}

/// The level of a virtual file system that `path` names (API 0.9), not a folder of API 0.4–0.8.
pub fn vfs_level(path: &Path) -> Option<PluginFolder<'_>> {
    plugin_folder(path).filter(|p| p.chain)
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

/// Whether `path` is a virtual folder (read-only, not watched, no git status or folder sizes).
pub fn is_virtual(path: &Path) -> bool {
    is_this_pc(path)
        || is_trash(path)
        || mount_device(path).is_some()
        || server_root(path).is_some()
        || plugin_folder(path).is_some()
}

/// The folder "Up" leads to: the parent folder; from a share its server's share list; from a drive root or the
/// file system root "This PC" (with `drives_in_this_pc`); none from "This PC" itself or a share list.
pub fn parent(path: &Path, drives_in_this_pc: bool) -> Option<std::path::PathBuf> {
    if let Some(level) = vfs_level(path) {
        // A level goes up to the one above it, the top of the file system to nothing.
        return crate::chain::parent(path.to_str()?, level.argument).map(std::path::PathBuf::from);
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
    fn plugin_folders_split_into_their_parts() {
        let parts = plugin_folder(Path::new("::Plugin:tags/tag/Work/2026"));
        assert_eq!(parts, Some(PluginFolder { plugin: "tags", folder: "tag", argument: "Work/2026", chain: false }));
    }

    #[test]
    fn a_plugin_folder_without_argument_has_an_empty_one() {
        let parts = plugin_folder(Path::new("::Plugin:tags/all"));
        assert_eq!(parts.map(|p| p.argument), Some(""));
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

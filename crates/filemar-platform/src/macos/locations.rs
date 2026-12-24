//! Sidebar locations on macOS: the home folder with the user folders in it, and the mounted volumes the Finder shows.
//! Nothing here touches a network server.

use super::file_url;
use super::mounts::{self, Mount};
use crate::LocationName;
use crate::types::{DevicePath, DiskSpace, Location, LocationGroup, LocationKind, NetworkSource};
use filemar_fs::path::LocalPath;
use objc2::rc::autoreleasepool;
use objc2_foundation::{NSURLVolumeIsEjectableKey, NSURLVolumeIsInternalKey, NSURLVolumeIsRemovableKey};
use std::path::{Path, PathBuf};

/// Where volumes are mounted; the volume the system started from has a link to `/` there, named like it.
const VOLUMES: &str = "/Volumes";

/// The user folders in the home folder, in the sidebar's order. On the disk they have these names in every language;
/// the Finder translates them, and so does filemar.
const USER_FOLDERS: [(&str, LocationKind); 6] = [
    ("Desktop", LocationKind::Desktop),
    ("Downloads", LocationKind::Downloads),
    ("Documents", LocationKind::Documents),
    ("Pictures", LocationKind::Pictures),
    ("Music", LocationKind::Music),
    ("Movies", LocationKind::Videos),
];

/// The home folder and those of its user folders that exist.
pub(super) fn user_folders() -> Vec<Location> {
    let Some(home) = dirs::home_dir() else { return Vec::new() };
    let home_path = LocalPath::from_system(&home);
    let mut result = vec![Location::new(folder_name(&home), home_path, LocationGroup::User, LocationKind::Home)];
    // Only looked at, never opened: macOS asks the user before a program may read some of them.
    result.extend(
        USER_FOLDERS.iter().map(|(name, kind)| (home.join(name), *kind)).filter(|(path, _)| path.is_dir()).map(
            |(path, kind)| Location::new(LocationName::OfKind, LocalPath::from_system(path), LocationGroup::User, kind),
        ),
    );
    result
}

fn folder_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned())
}

/// The volumes the Finder shows, the one the system started from included.
pub(super) fn volumes() -> Vec<Location> {
    mounts::mounts().into_iter().filter(Mount::browsable).map(location).collect()
}

fn location(mount: Mount) -> Location {
    let name = match mount.is_root() {
        true => root_name().map_or(LocationName::FileSystem, LocationName::Given),
        false => LocationName::Given(folder_name(&mount.point)),
    };
    let path = LocalPath::from_system(&mount.point);
    if mount.is_network() {
        let kind = LocationKind::NetworkDrive { connected: true };
        return Location {
            network: Some(NetworkSource::Mount(mount.source)),
            ..Location::new(name, path, LocationGroup::Network, kind)
        };
    }
    let kind = if mount.is_optical() {
        LocationKind::OpticalDrive
    } else if removable(&mount) {
        LocationKind::RemovableDrive
    } else {
        LocationKind::FixedDrive
    };
    Location {
        device: DevicePath::of_mount_source(&mount.source),
        ..Location::new(name, path, LocationGroup::Drives, kind)
    }
}

/// A volume the Finder offers to eject: on an external disk, a card or a disk image.
fn removable(mount: &Mount) -> bool {
    if mount.is_root() {
        return false;
    }
    autoreleasepool(|_| {
        let Ok(url) = file_url::of(&mount.point) else { return false };
        // SAFETY: constants of the framework.
        let (ejectable, removable, internal) =
            unsafe { (NSURLVolumeIsEjectableKey, NSURLVolumeIsRemovableKey, NSURLVolumeIsInternalKey) };
        file_url::flag(&url, ejectable) == Some(true)
            || file_url::flag(&url, removable) == Some(true)
            || file_url::flag(&url, internal) == Some(false)
    })
}

/// The name of the volume the system started from ("Macintosh HD").
fn root_name() -> Option<String> {
    let entries = std::fs::read_dir(VOLUMES).ok()?;
    let root = PathBuf::from("/");
    let link = entries.flatten().find(|e| std::fs::read_link(e.path()).is_ok_and(|target| target == root))?;
    Some(link.file_name().to_string_lossy().into_owned())
}

pub(super) fn disk_space(path: &Path) -> Option<DiskSpace> {
    let stat = rustix::fs::statfs(path).ok()?;
    let block = u64::from(stat.f_bsize);
    Some(DiskSpace { total: stat.f_blocks.saturating_mul(block), free: stat.f_bavail.saturating_mul(block) })
}

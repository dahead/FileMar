//! Sidebar locations: home and XDG user folders, GTK bookmarks, mounted volumes and
//! network shares mounted by GVFS. Nothing here touches a network server.

use super::cloud_mounts::{self, MountProgram};
use super::mount_table::Mount;
use super::user_dirs::{self, XdgUserDir};
use super::xdg;
use crate::LocationName;
use crate::types::{DevicePath, DiskSpace, Location, LocationGroup, LocationKind, NetworkSource};
use filemar_fs::path::{HostName, LocalPath};
use std::path::{Path, PathBuf};

/// The home folder and the XDG user folders the sidebar shows (those that exist and are not the home itself).
pub(crate) fn user_folders() -> Vec<Location> {
    let home = xdg::home();
    let dirs = user_dirs::read(&home);
    let home_location = Location::new(folder_name(&home), local(&home), LocationGroup::User, LocationKind::Home);
    let mut result = vec![home_location];
    for dir in XdgUserDir::SIDEBAR {
        if let Some((_, path)) = dirs.iter().find(|(d, p)| *d == dir && *p != home && p.is_dir()) {
            result.push(Location::new(folder_name(path), local(path), LocationGroup::User, dir.location_kind()));
        }
    }
    result
}

fn local(path: &Path) -> LocalPath {
    LocalPath::from_system(path)
}

fn folder_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned())
}

/// GTK bookmarks: `file:///path optional label` per line; other schemes (sftp://, smb://) are skipped.
pub(crate) fn parse_bookmarks(text: &str) -> Vec<Location> {
    text.lines()
        .filter_map(|line| {
            let (uri, label) = line.split_once(' ').map_or((line, None), |(u, l)| (u, Some(l.trim())));
            let path = xdg::uri_to_path(uri.trim())?;
            let name = label.filter(|l| !l.is_empty()).map_or_else(|| folder_name(&path), str::to_owned);
            Some(Location::new(name, local(&path), LocationGroup::Bookmarks, LocationKind::Folder))
        })
        .collect()
}

/// The GTK bookmarks (shared with Nautilus and the GTK file dialog), for "Import from the system".
pub(crate) fn bookmarks() -> Vec<Location> {
    parse_bookmarks(&std::fs::read_to_string(xdg::config_home().join("gtk-3.0/bookmarks")).unwrap_or_default())
}

/// File systems that show the kernel's state as files; their sizes are invented (`/proc/kcore`: 128 TB).
const PSEUDO_FS: &[&str] = &[
    "proc",
    "sysfs",
    "devpts",
    "cgroup",
    "cgroup2",
    "securityfs",
    "debugfs",
    "tracefs",
    "configfs",
    "pstore",
    "bpf",
    "binfmt_misc",
    "fusectl",
    "efivarfs",
    "selinuxfs",
];

/// The file systems at and below `root`: the mount points below it, and whether `root` itself lies in a file system
/// with invented sizes (the mount with the longest path that holds it; of two mounts at one path the later one covers
/// the earlier).
pub(super) fn volumes(root: &Path) -> filemar_fs::listing::Volumes {
    let mut volumes = filemar_fs::listing::Volumes::default();
    let mut holder = 0;
    for mount in Mount::all() {
        if root.starts_with(&mount.point) {
            let depth = mount.point.components().count();
            if depth >= holder {
                holder = depth;
                volumes.no_sizes = PSEUDO_FS.contains(&mount.fs.as_str());
            }
        } else if mount.point.starts_with(root) {
            volumes.mount_points.insert(mount.point);
        }
    }
    volumes
}

const NETWORK_FS: &[&str] = &["nfs", "nfs4", "cifs", "smb3", "smbfs", "fuse.sshfs", "davfs", "fuse.davfs2", "9p"];

/// File systems of CDs, DVDs and Blu-ray discs.
const OPTICAL_FS: &[&str] = &["udf", "iso9660"];

/// Mounts worth showing: the root file system, everything below /media, /run/media and /mnt, network file systems
/// anywhere outside the system folders, and the other local volumes outside them (a partition of its own at /home
/// or /data) – each device once, and not a part of a volume mounted on its own (a bind mount, a btrfs subvolume).
fn shown_mounts(mounts: &[Mount]) -> Vec<Location> {
    let mut result = Vec::new();
    for Mount { point, fs, source, whole_volume } in mounts {
        let mount_point = point.to_string_lossy();
        let fs = fs.as_str();
        let network = NETWORK_FS.contains(&fs) || MountProgram::of_file_system(fs).is_some();
        let removable = ["/media/", "/run/media/"].iter().any(|p| mount_point.starts_with(p));
        let system = ["/proc", "/sys", "/dev", "/run", "/boot", "/snap", "/var", "/tmp", "/usr", "/efi"]
            .iter()
            .any(|p| mount_point == *p || mount_point.starts_with(&format!("{p}/")));
        let device = DevicePath::of_mount_source(source);
        let listed = |l: &Location| *l.path == **point || device.is_some() && l.device.as_ref() == device.as_ref();
        let own_volume = device.is_some() && *whole_volume && !system;
        let local = mount_point == "/" || removable || mount_point.starts_with("/mnt/") || own_volume;
        if !(local || network && !system) || result.iter().any(listed) {
            continue;
        }
        let path = LocalPath::from_system(point);
        let name = if mount_point == "/" { LocationName::FileSystem } else { LocationName::Given(folder_name(&path)) };
        let mut loc = if network {
            Location::new(name, path, LocationGroup::Network, LocationKind::NetworkDrive { connected: true })
        } else if removable && (OPTICAL_FS.contains(&fs) || source.starts_with("/dev/sr")) {
            Location::new(name, path, LocationGroup::Drives, LocationKind::OpticalDrive)
        } else if removable {
            Location::new(name, path, LocationGroup::Drives, LocationKind::RemovableDrive)
        } else {
            Location::new(name, path, LocationGroup::Drives, LocationKind::FixedDrive)
        };
        if network {
            loc.network = Some(NetworkSource::Mount(source.clone()));
        } else {
            loc.device = device;
        }
        result.push(loc);
    }
    result
}

/// The drives and network locations; mounted cloud storage is not among them, it has its place with the cloud folders.
pub(super) fn mounts() -> Vec<Location> {
    let mounts = Mount::all();
    let cloud = cloud_mounts::cloud_mounts(&mounts);
    let mut result = named_mounts(&mounts);
    result.retain(|l| !cloud.iter().any(|c| c.path == l.path));
    result
}

/// Everything mounted that is worth showing, cloud storage included.
pub(super) fn all_mounts() -> Vec<Location> {
    named_mounts(&Mount::all())
}

fn named_mounts(mounts: &[Mount]) -> Vec<Location> {
    let mut result = shown_mounts(mounts);
    name_by_label(&mut result);
    result.extend(gvfs_mounts());
    result
}

/// Volumes with a file system label are named by it (`/dev/disk/by-label/<label>` links to the device).
fn name_by_label(locations: &mut [Location]) {
    if locations.iter().all(|l| l.device.is_none()) {
        return;
    }
    let Ok(entries) = std::fs::read_dir("/dev/disk/by-label") else { return };
    let labels: Vec<(PathBuf, String)> = entries
        .flatten()
        .filter_map(|e| Some((std::fs::canonicalize(e.path()).ok()?, unescape_udev(&e.file_name().to_string_lossy()))))
        .collect();
    for loc in locations {
        let Some(device) = loc.device.as_ref().and_then(|d| std::fs::canonicalize(d.as_path()).ok()) else { continue };
        if let Some((_, label)) = labels.iter().find(|(d, _)| *d == device) {
            loc.name = LocationName::Given(label.clone());
        }
    }
}

/// udev link names escape unsafe bytes as `\x20`.
fn unescape_udev(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes.get(i + 2..i + 4).filter(|_| bytes[i] == b'\\' && bytes.get(i + 1) == Some(&b'x'));
        match hex.and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok()) {
            Some(b) => {
                out.push(b);
                i += 4;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Shares mounted through the file manager (`$XDG_RUNTIME_DIR/gvfs/smb-share:server=srv,share=data`).
fn gvfs_mounts() -> Vec<Location> {
    let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR") else { return Vec::new() };
    let Ok(entries) = std::fs::read_dir(Path::new(&runtime).join("gvfs")) else { return Vec::new() };
    entries.flatten().map(|e| gvfs_location(&e.file_name().to_string_lossy(), local(&e.path()))).collect()
}

pub(crate) fn gvfs_location(name: &str, path: LocalPath) -> Location {
    let (scheme, params) = name.split_once(':').unwrap_or((name, ""));
    // GVfs writes what a file name or its own form cannot hold (spaces, commas) in the percent form.
    let param = |key: &str| {
        let value = params.split(',').find_map(|p| p.strip_prefix(key)?.strip_prefix('='))?;
        Some(percent_encoding::percent_decode_str(value).decode_utf8_lossy())
    };
    let display = match (param("share"), param("host").or(param("server"))) {
        (Some(share), Some(server)) => format!("{share} on {server}"),
        (None, Some(server)) => server.into_owned(),
        _ => name.to_owned(),
    };
    let mut loc = Location::new(display, path, LocationGroup::Network, LocationKind::NetworkDrive { connected: true });
    let host = param("host").or(param("server")).and_then(|host| HostName::new(&host));
    loc.network =
        Some(NetworkSource::Gvfs { scheme: scheme.trim_end_matches("-share").to_ascii_lowercase().into(), host });
    loc
}

pub(super) fn disk_space(path: &Path) -> Option<DiskSpace> {
    let st = rustix::fs::statvfs(path).ok()?;
    Some(DiskSpace { total: st.f_blocks * st.f_frsize, free: st.f_bavail * st.f_frsize })
}

//! Sidebar locations: home and XDG user folders, GTK bookmarks, mounted volumes (`/proc/self/mountinfo`) and
//! network shares mounted by GVFS. Nothing here touches a network server.

use super::xdg;
use crate::types::{DiskSpace, Location, LocationGroup, LocationKind};
use std::path::{Path, PathBuf};

/// `XDG_<NAME>_DIR="$HOME/Folder"` lines of `user-dirs.dirs`.
pub(crate) fn parse_user_dirs(text: &str, home: &Path) -> Vec<(String, PathBuf)> {
    let mut result = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
        let Some((key, value)) = line.split_once('=') else { continue };
        let Some(name) = key.strip_prefix("XDG_").and_then(|k| k.strip_suffix("_DIR")) else { continue };
        let value = value.trim().trim_matches('"');
        let path = match value.strip_prefix("$HOME") {
            Some(rest) => home.join(rest.trim_start_matches('/')),
            None => PathBuf::from(value),
        };
        if path.is_absolute() {
            result.push((name.to_owned(), path));
        }
    }
    result
}

pub(crate) fn user_folders() -> Vec<Location> {
    let home = xdg::home();
    let text = std::fs::read_to_string(xdg::config_home().join("user-dirs.dirs")).unwrap_or_default();
    let dirs = parse_user_dirs(&text, &home);
    let mut result = vec![Location::new(folder_name(&home), &home, LocationGroup::User, LocationKind::Home)];
    for (key, kind) in [
        ("DESKTOP", LocationKind::Desktop),
        ("DOWNLOAD", LocationKind::Downloads),
        ("DOCUMENTS", LocationKind::Documents),
        ("PICTURES", LocationKind::Pictures),
        ("MUSIC", LocationKind::Music),
        ("VIDEOS", LocationKind::Videos),
    ] {
        if let Some((_, path)) = dirs.iter().find(|(k, p)| k == key && *p != home && p.is_dir()) {
            result.push(Location::new(folder_name(path), path, LocationGroup::User, kind));
        }
    }
    result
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
            Some(Location::new(name, path, LocationGroup::Bookmarks, LocationKind::Folder))
        })
        .collect()
}

/// The GTK bookmarks (shared with Nautilus and the GTK file dialog), for "Import from the system".
pub(crate) fn bookmarks() -> Vec<Location> {
    parse_bookmarks(&std::fs::read_to_string(xdg::config_home().join("gtk-3.0/bookmarks")).unwrap_or_default())
}

/// `\040` style escapes in mountinfo paths.
fn unescape_octal(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let octal =
            bytes.get(i + 1..i + 4).filter(|d| bytes[i] == b'\\' && d.iter().all(|c| (b'0'..=b'7').contains(c)));
        match octal {
            Some(d) => {
                out.push((d[0] - b'0') * 64 + (d[1] - b'0') * 8 + (d[2] - b'0'));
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

/// The file systems at and below `root`, from the text of `/proc/self/mountinfo`: the mount points below it, and
/// whether `root` itself lies in a file system with invented sizes (the mount with the longest path that holds
/// it; of two mounts at one path the later one covers the earlier).
pub(crate) fn parse_volumes(text: &str, root: &Path) -> filemar_fs::listing::Volumes {
    let mut volumes = filemar_fs::listing::Volumes::default();
    let mut holder = 0;
    for line in text.lines() {
        let Some((left, right)) = line.split_once(" - ") else { continue };
        let Some(mount_point) = left.split(' ').nth(4).map(unescape_octal) else { continue };
        let fs = right.split(' ').next().unwrap_or_default();
        let mount_point = PathBuf::from(mount_point);
        if root.starts_with(&mount_point) {
            let depth = mount_point.components().count();
            if depth >= holder {
                holder = depth;
                volumes.no_sizes = PSEUDO_FS.contains(&fs);
            }
        } else if mount_point.starts_with(root) {
            volumes.mount_points.insert(mount_point);
        }
    }
    volumes
}

/// [`parse_volumes`] of the mounts as they are now.
pub(super) fn volumes(root: &Path) -> filemar_fs::listing::Volumes {
    parse_volumes(&std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default(), root)
}

const NETWORK_FS: &[&str] =
    &["nfs", "nfs4", "cifs", "smb3", "smbfs", "fuse.sshfs", "fuse.rclone", "davfs", "fuse.davfs2", "9p"];

/// File systems of CDs, DVDs and Blu-ray discs.
const OPTICAL_FS: &[&str] = &["udf", "iso9660"];

/// Mounts worth showing: the root file system, everything below /media, /run/media and /mnt, network file systems
/// anywhere outside the system folders, and the other local volumes outside them (a partition of its own at /home
/// or /data) – each device once, and not a part of a volume mounted on its own (a bind mount, a btrfs subvolume).
pub(crate) fn parse_mountinfo(text: &str) -> Vec<Location> {
    let mut result = Vec::new();
    for line in text.lines() {
        let Some((left, right)) = line.split_once(" - ") else { continue };
        let mut fields = left.split(' ');
        let whole_volume = fields.nth(3) == Some("/");
        let Some(mount_point) = fields.next().map(unescape_octal) else { continue };
        let mut right = right.split(' ');
        let (Some(fs), Some(source)) = (right.next(), right.next().map(unescape_octal)) else { continue };
        let network = NETWORK_FS.contains(&fs);
        let removable = ["/media/", "/run/media/"].iter().any(|p| mount_point.starts_with(p));
        let system = ["/proc", "/sys", "/dev", "/run", "/boot", "/snap", "/var", "/tmp", "/usr", "/efi"]
            .iter()
            .any(|p| mount_point == *p || mount_point.starts_with(&format!("{p}/")));
        let device = source.starts_with("/dev/");
        let listed = |l: &Location| l.path == Path::new(&mount_point) || device && l.device.as_ref() == Some(&source);
        let own_volume = device && whole_volume && !system;
        let local = mount_point == "/" || removable || mount_point.starts_with("/mnt/") || own_volume;
        if !(local || network && !system) || result.iter().any(listed) {
            continue;
        }
        let path = PathBuf::from(&mount_point);
        let name = if mount_point == "/" { "File System".to_owned() } else { folder_name(&path) };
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
            loc.remote = Some(source);
        } else if source.starts_with("/dev/") {
            loc.device = Some(source);
        }
        result.push(loc);
    }
    result
}

pub(super) fn mounts() -> Vec<Location> {
    let mut result = parse_mountinfo(&std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default());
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
        let Some(device) = loc.device.as_deref().and_then(|d| std::fs::canonicalize(d).ok()) else { continue };
        if let Some((_, label)) = labels.iter().find(|(d, _)| *d == device) {
            loc.name.clone_from(label);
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
    entries.flatten().map(|e| gvfs_location(&e.file_name().to_string_lossy(), e.path())).collect()
}

pub(crate) fn gvfs_location(name: &str, path: PathBuf) -> Location {
    let (scheme, params) = name.split_once(':').unwrap_or((name, ""));
    let param = |key: &str| params.split(',').find_map(|p| p.strip_prefix(key)?.strip_prefix('='));
    let display = match (param("share"), param("host").or(param("server"))) {
        (Some(share), Some(server)) => format!("{share} on {server}"),
        (None, Some(server)) => server.to_owned(),
        _ => name.to_owned(),
    };
    let mut loc = Location::new(display, path, LocationGroup::Network, LocationKind::NetworkDrive { connected: true });
    loc.remote =
        Some(format!("{}://{}", scheme.trim_end_matches("-share"), param("host").or(param("server")).unwrap_or("")));
    loc
}

pub(super) fn disk_space(path: &Path) -> Option<DiskSpace> {
    let st = rustix::fs::statvfs(path).ok()?;
    Some(DiskSpace { total: st.f_blocks * st.f_frsize, free: st.f_bavail * st.f_frsize })
}

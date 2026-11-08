//! Drives for the sidebar: local volumes, mapped network drives (connected and remembered ones) and free space.
//! Nothing here contacts a network server, so building the list never hangs.

use super::util::{from_wide_string, wide};
use crate::{DiskSpace, Location, LocationGroup, LocationKind};
use std::path::Path;
use windows::Win32::Foundation::{ERROR_CONNECTION_UNAVAIL, ERROR_MORE_DATA, ERROR_SUCCESS, HANDLE};
use windows::Win32::NetworkManagement::WNet::{
    NET_RESOURCE_SCOPE, NET_RESOURCE_TYPE, NETRESOURCEW, WNET_OPEN_ENUM_USAGE, WNetCloseEnum, WNetEnumResourceW,
    WNetGetConnectionW, WNetOpenEnumW,
};
use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};
use windows::core::{PCWSTR, PWSTR};

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_REMOTE: u32 = 4;
const DRIVE_CDROM: u32 = 5;
const DRIVE_RAMDISK: u32 = 6;
const RESOURCE_REMEMBERED: NET_RESOURCE_SCOPE = NET_RESOURCE_SCOPE(3);
const RESOURCETYPE_DISK: NET_RESOURCE_TYPE = NET_RESOURCE_TYPE(1);

/// Remote path of a mapped drive (`\\server\share`) and whether it is connected right now.
fn remote_path(letter: char) -> Option<(String, bool)> {
    let device = wide(format!("{letter}:"));
    let mut buf = vec![0u16; 512];
    let mut len = buf.len() as u32;
    let mut rc = unsafe { WNetGetConnectionW(PCWSTR(device.as_ptr()), Some(PWSTR(buf.as_mut_ptr())), &mut len) };
    if rc == ERROR_MORE_DATA {
        buf.resize(len as usize, 0);
        rc = unsafe { WNetGetConnectionW(PCWSTR(device.as_ptr()), Some(PWSTR(buf.as_mut_ptr())), &mut len) };
    }
    (rc == ERROR_SUCCESS || rc == ERROR_CONNECTION_UNAVAIL).then(|| (from_wide_string(&buf), rc == ERROR_SUCCESS))
}

/// Display name like Explorer: "share (\\server) (S:)".
pub fn network_display_name(remote: &str, letter: char) -> String {
    match remote.trim_start_matches('\\').split_once('\\') {
        Some((server, share)) => format!("{share} (\\\\{server}) ({letter}:)"),
        None => format!("{remote} ({letter}:)"),
    }
}

fn volume_label(root: &[u16]) -> Option<String> {
    let mut label = [0u16; 261];
    unsafe { GetVolumeInformationW(PCWSTR(root.as_ptr()), Some(&mut label), None, None, None, None) }.ok()?;
    Some(from_wide_string(&label)).filter(|l| !l.is_empty())
}

fn local_drive(letter: char, kind: u32, root: &[u16]) -> Location {
    let (default_name, kind) = match kind {
        DRIVE_REMOVABLE => ("USB Drive", LocationKind::RemovableDrive),
        DRIVE_CDROM => ("DVD Drive", LocationKind::OpticalDrive),
        _ => ("Local Disk", LocationKind::FixedDrive),
    };
    // Optical drives may spin up for the label: keep the default name.
    let label = if kind == LocationKind::OpticalDrive { None } else { volume_label(root) };
    let name = format!("{} ({letter}:)", label.as_deref().unwrap_or(default_name));
    Location::new(name, format!("{letter}:\\"), LocationGroup::Drives, kind)
}

fn network_drive(letter: char, remote: String, connected: bool) -> Location {
    let kind = LocationKind::NetworkDrive { connected };
    let mut loc =
        Location::new(network_display_name(&remote, letter), format!("{letter}:\\"), LocationGroup::Network, kind);
    loc.remote = Some(remote);
    loc
}

pub fn drives() -> Vec<Location> {
    let mask = unsafe { GetLogicalDrives() };
    let mut result = Vec::new();
    for (bit, letter) in ('A'..='Z').enumerate() {
        if mask & (1 << bit) == 0 {
            continue;
        }
        let root = wide(format!("{letter}:\\"));
        match unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } {
            DRIVE_REMOTE => {
                let (remote, connected) = remote_path(letter).unwrap_or_default();
                result.push(network_drive(letter, remote, connected));
            }
            kind @ (DRIVE_REMOVABLE | DRIVE_FIXED | DRIVE_CDROM | DRIVE_RAMDISK) => {
                result.push(local_drive(letter, kind, &root));
            }
            _ => {}
        }
    }
    for (letter, remote) in remembered_mappings() {
        if mask & (1 << (letter as u8 - b'A')) == 0 {
            result.push(network_drive(letter, remote, false));
        }
    }
    result
}

/// Remembered drive mappings (shown by Explorer with a red X when not connected, e.g. without VPN).
fn remembered_mappings() -> Vec<(char, String)> {
    let mut result = Vec::new();
    let mut handle = HANDLE::default();
    let usage = WNET_OPEN_ENUM_USAGE(0);
    if unsafe { WNetOpenEnumW(RESOURCE_REMEMBERED, RESOURCETYPE_DISK, usage, None, &mut handle) } != ERROR_SUCCESS {
        return result;
    }
    // u64 storage for alignment of the NETRESOURCEW structs at its start.
    let mut buffer = vec![0u64; 2048];
    loop {
        let mut count = u32::MAX;
        let mut size = (buffer.len() * 8) as u32;
        let rc = unsafe { WNetEnumResourceW(handle, &mut count, buffer.as_mut_ptr().cast(), &mut size) };
        if rc != ERROR_SUCCESS {
            break;
        }
        let items = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<NETRESOURCEW>(), count as usize) };
        for item in items {
            let local = unsafe { item.lpLocalName.to_string() }.unwrap_or_default();
            let remote = unsafe { item.lpRemoteName.to_string() }.unwrap_or_default();
            let mut chars = local.chars();
            if let (Some(letter), Some(':'), None) = (chars.next(), chars.next(), chars.next())
                && letter.is_ascii_alphabetic()
            {
                result.push((letter.to_ascii_uppercase(), remote));
            }
        }
    }
    unsafe {
        let _ = WNetCloseEnum(handle);
    }
    result
}

pub fn disk_space(path: &Path) -> Option<DiskSpace> {
    let wide = super::util::wide_path(path);
    let (mut free, mut total) = (0u64, 0u64);
    unsafe { GetDiskFreeSpaceExW(PCWSTR(wide.as_ptr()), Some(&mut free), Some(&mut total), None) }.ok()?;
    Some(DiskSpace { total, free })
}

/// Calls `changed` when drive letters come or go (a stick plugged in or ejected): the letter mask is cheap to
/// read, so a thread compares it every two seconds.
pub fn watch(changed: Box<dyn Fn() + Send>) {
    let spawned = std::thread::Builder::new().name("volume-watch".into()).spawn(move || {
        let mut last = unsafe { GetLogicalDrives() };
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let now = unsafe { GetLogicalDrives() };
            if now != last {
                last = now;
                changed();
            }
        }
    });
    if let Err(e) = spawned {
        eprintln!("filemar: cannot watch the drives: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_drive_is_listed() {
        let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        let drives = drives();
        let c = drives.iter().find(|d| d.path == Path::new(&format!("{system}\\"))).expect("system drive");
        assert_eq!(c.kind, LocationKind::FixedDrive);
        assert!(c.name.ends_with(&format!("({system})")));
        let space = disk_space(&c.path).unwrap();
        assert!(space.total > 0 && space.free <= space.total);
    }

    #[test]
    fn display_names() {
        assert_eq!(network_display_name(r"\\srv\data", 'S'), r"data (\\srv) (S:)");
        assert_eq!(network_display_name("odd", 'T'), "odd (T:)");
    }
}

//! Drives for the sidebar: local volumes, mapped network drives (connected and remembered ones) and free space.
//! Nothing here contacts a network server, so building the list never hangs.

use super::util::{KernelPath, WideString, from_wide_string};
use crate::LocationName;
use crate::types::{DiskSpace, Location, LocationGroup, LocationKind, NetworkSource};
use filemar_fs::path::{DriveLetter, UncPath};
use std::path::Path;
use windows::Win32::Foundation::{ERROR_CONNECTION_UNAVAIL, ERROR_MORE_DATA, ERROR_SUCCESS, HANDLE};
use windows::Win32::NetworkManagement::WNet::{
    NET_RESOURCE_SCOPE, NET_RESOURCE_TYPE, NETRESOURCEW, WNET_OPEN_ENUM_USAGE, WNetCloseEnum, WNetEnumResourceW,
    WNetGetConnectionW, WNetOpenEnumW,
};
use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};
use windows::core::PWSTR;

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_REMOTE: u32 = 4;
const DRIVE_CDROM: u32 = 5;
const DRIVE_RAMDISK: u32 = 6;
const RESOURCE_REMEMBERED: NET_RESOURCE_SCOPE = NET_RESOURCE_SCOPE(3);
const RESOURCETYPE_DISK: NET_RESOURCE_TYPE = NET_RESOURCE_TYPE(1);

/// The share a drive is mapped to.
struct Mapping {
    /// `None` when the system names no UNC path.
    share: Option<UncPath>,
    /// Connected right now (else only remembered).
    connected: bool,
}

/// The share of a mapped drive and whether it is connected right now.
fn mapping(letter: DriveLetter) -> Option<Mapping> {
    let device = WideString::new(letter.device()).ok()?;
    let mut buf = vec![0u16; 512];
    let mut len = buf.len() as u32;
    // SAFETY: `device` is a `WideString`; `len` announces the length of `buf` in characters.
    let mut rc = unsafe { WNetGetConnectionW(device.as_pcwstr(), Some(PWSTR(buf.as_mut_ptr())), &mut len) };
    if rc == ERROR_MORE_DATA {
        buf.resize(len as usize, 0);
        // SAFETY: as above; `buf` now has the length the first call asked for.
        rc = unsafe { WNetGetConnectionW(device.as_pcwstr(), Some(PWSTR(buf.as_mut_ptr())), &mut len) };
    }
    let share = UncPath::parse(&from_wide_string(&buf));
    (rc == ERROR_SUCCESS || rc == ERROR_CONNECTION_UNAVAIL).then_some(Mapping { share, connected: rc == ERROR_SUCCESS })
}

/// Display name like Explorer: "share (\\server) (S:)".
fn network_display_name(share: Option<&UncPath>, letter: DriveLetter) -> String {
    match share {
        Some(share) => format!("{} (\\\\{}) ({letter})", share.share(), share.server()),
        None => letter.to_string(),
    }
}

fn volume_label(root: &KernelPath) -> Option<String> {
    let mut label = [0u16; 261];
    // SAFETY: a `KernelPath` ends with a NUL; the label buffer carries its own length.
    unsafe { GetVolumeInformationW(root.as_pcwstr(), Some(&mut label), None, None, None, None) }.ok()?;
    Some(from_wide_string(&label)).filter(|l| !l.is_empty())
}

fn local_drive(letter: DriveLetter, kind: u32, root: &KernelPath) -> Location {
    let kind = match kind {
        DRIVE_REMOVABLE => LocationKind::RemovableDrive,
        DRIVE_CDROM => LocationKind::OpticalDrive,
        _ => LocationKind::FixedDrive,
    };
    // Optical drives may spin up for the label: named by their kind.
    let label = if kind == LocationKind::OpticalDrive { None } else { volume_label(root) };
    Location::new(LocationName::Drive { label, letter }, letter.root(), LocationGroup::Drives, kind)
}

fn network_drive(letter: DriveLetter, Mapping { share, connected }: Mapping) -> Location {
    let kind = LocationKind::NetworkDrive { connected };
    let name = network_display_name(share.as_ref(), letter);
    Location {
        network: share.map(|share| NetworkSource::Drive { letter, share }),
        ..Location::new(name, letter.root(), LocationGroup::Network, kind)
    }
}

pub(super) fn drives() -> Vec<Location> {
    // SAFETY: a plain query.
    let mask = unsafe { GetLogicalDrives() };
    let mut result = Vec::new();
    for letter in DriveLetter::all().filter(|l| mask & l.bit() != 0) {
        let Ok(root) = KernelPath::new(letter.root().as_path()) else { continue };
        // SAFETY: a `KernelPath` ends with a NUL.
        match unsafe { GetDriveTypeW(root.as_pcwstr()) } {
            DRIVE_REMOTE => {
                let mapping = mapping(letter).unwrap_or(Mapping { share: None, connected: false });
                result.push(network_drive(letter, mapping));
            }
            kind @ (DRIVE_REMOVABLE | DRIVE_FIXED | DRIVE_CDROM | DRIVE_RAMDISK) => {
                result.push(local_drive(letter, kind, &root));
            }
            _ => {}
        }
    }
    for (letter, share) in remembered_mappings() {
        if mask & letter.bit() == 0 {
            result.push(network_drive(letter, Mapping { share, connected: false }));
        }
    }
    result
}

/// Remembered drive mappings (shown by Explorer with a red X when not connected, e.g. without VPN).
fn remembered_mappings() -> Vec<(DriveLetter, Option<UncPath>)> {
    let mut result = Vec::new();
    let mut handle = HANDLE::default();
    let usage = WNET_OPEN_ENUM_USAGE(0);
    // SAFETY: `handle` is a valid out value; the enumeration is closed below.
    if unsafe { WNetOpenEnumW(RESOURCE_REMEMBERED, RESOURCETYPE_DISK, usage, None, &mut handle) } != ERROR_SUCCESS {
        return result;
    }
    // u64 storage for alignment of the NETRESOURCEW structs at its start.
    let mut buffer = vec![0u64; 2048];
    loop {
        let mut count = u32::MAX;
        let mut size = (buffer.len() * 8) as u32;
        // SAFETY: the enumeration is open; `size` announces the bytes of `buffer`.
        let rc = unsafe { WNetEnumResourceW(handle, &mut count, buffer.as_mut_ptr().cast(), &mut size) };
        if rc != ERROR_SUCCESS {
            break;
        }
        // SAFETY: the call above wrote `count` structures to the start of `buffer`, which is 8-byte aligned and not
        // written while `items` is read.
        let items = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<NETRESOURCEW>(), count as usize) };
        // A connection that uses no local device has a null local name, and reading a null string would crash.
        // SAFETY: a name that is not null points to a NUL-terminated string inside `buffer`.
        let text = |s: PWSTR| if s.is_null() { String::new() } else { unsafe { s.to_string() }.unwrap_or_default() };
        for item in items {
            let local = text(item.lpLocalName);
            let remote = text(item.lpRemoteName);
            // Only drive mappings (`S:`), not connections without a letter.
            if let Some(letter) = DriveLetter::of(Path::new(&local)).filter(|_| local.len() == 2) {
                result.push((letter, UncPath::parse(&remote)));
            }
        }
    }
    // SAFETY: the enumeration was opened above and is closed once.
    unsafe {
        let _ = WNetCloseEnum(handle);
    }
    result
}

pub(super) fn disk_space(path: &Path) -> Option<DiskSpace> {
    let wide = KernelPath::new(path).ok()?;
    let (mut free, mut total) = (0u64, 0u64);
    // SAFETY: a `KernelPath` ends with a NUL; both numbers are valid out values.
    unsafe { GetDiskFreeSpaceExW(wide.as_pcwstr(), Some(&mut free), Some(&mut total), None) }.ok()?;
    Some(DiskSpace { total, free })
}

//! Whether a path can go to the Recycle Bin: only on a fixed disk (network and removable drives have none), not
//! where the user set the bin of that volume to delete at once, and only up to the bin's size on that volume.

use super::registry::Key;
use super::util::{KernelPath, from_wide_string};
use filemar_fs::transfer::TrashRoom;
use std::path::Path;
use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetVolumeNameForVolumeMountPointW, GetVolumePathNameW};

/// `GetDriveTypeW`: a fixed disk.
const DRIVE_FIXED: u32 = 3;
/// Where Explorer keeps the bin's settings per volume (by its GUID).
const BIT_BUCKET: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume";

pub(super) fn room(path: &Path) -> TrashRoom {
    let Ok(full) = KernelPath::new(path) else { return TrashRoom::NoTrash };
    let mut root = [0u16; 512];
    // SAFETY: `full` is a `KernelPath`, the output buffer's length is passed along.
    if unsafe { GetVolumePathNameW(full.as_pcwstr(), &mut root) }.is_err() {
        return TrashRoom::NoTrash;
    }
    let root = KernelPath::from_buffer(&root);
    // SAFETY: a `KernelPath` ends with a NUL.
    if unsafe { GetDriveTypeW(root.as_pcwstr()) } != DRIVE_FIXED {
        return TrashRoom::NoTrash;
    }
    let Some(key) = bin_settings(&root) else { return TrashRoom::Unlimited };
    if key.dword("NukeOnDelete") == Some(1) {
        return TrashRoom::NoTrash;
    }
    key.dword("MaxCapacity").map_or(TrashRoom::Unlimited, |mb| TrashRoom::Limited(u64::from(mb) << 20))
}

/// The bin's settings for the volume mounted at `root`, if the user has any.
fn bin_settings(root: &KernelPath) -> Option<Key> {
    let mut name = [0u16; 64];
    // SAFETY: a `KernelPath` ends with a NUL, the output buffer's length is passed along.
    unsafe { GetVolumeNameForVolumeMountPointW(root.as_pcwstr(), &mut name) }.ok()?;
    // `\\?\Volume{GUID}\` names the volume's key.
    let volume = from_wide_string(&name);
    let guid = volume.find('{').and_then(|a| volume[a..].find('}').map(|b| &volume[a..=a + b]))?;
    Key::open_user(&format!(r"{BIT_BUCKET}\{guid}")).ok()
}

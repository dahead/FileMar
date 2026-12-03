//! Whether a path can go to the Recycle Bin: only on a fixed disk (network and removable drives have none), not
//! where the user set the bin of that volume to delete at once, and only up to the bin's size on that volume.

use super::registry::Key;
use super::util::{from_wide_string, wide_path};
use filemar_fs::transfer::TrashRoom;
use std::path::Path;
use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetVolumeNameForVolumeMountPointW, GetVolumePathNameW};
use windows::core::PCWSTR;

/// `GetDriveTypeW`: a fixed disk.
const DRIVE_FIXED: u32 = 3;
/// Where Explorer keeps the bin's settings per volume (by its GUID).
const BIT_BUCKET: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume";

pub(super) fn room(path: &Path) -> TrashRoom {
    let full = wide_path(path);
    let mut root = [0u16; 512];
    // SAFETY: NUL-terminated input, the output buffer's length is passed along.
    if unsafe { GetVolumePathNameW(PCWSTR(full.as_ptr()), &mut root) }.is_err() {
        return TrashRoom::NoTrash;
    }
    // SAFETY: `root` is NUL-terminated (written by the call above).
    if unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } != DRIVE_FIXED {
        return TrashRoom::NoTrash;
    }
    let Some(key) = bin_settings(&root) else { return TrashRoom::Unlimited };
    if key.dword("NukeOnDelete") == Some(1) {
        return TrashRoom::NoTrash;
    }
    key.dword("MaxCapacity").map_or(TrashRoom::Unlimited, |mb| TrashRoom::Limited(u64::from(mb) << 20))
}

/// The bin's settings for the volume mounted at `root` (NUL-terminated), if the user has any.
fn bin_settings(root: &[u16]) -> Option<Key> {
    let mut name = [0u16; 64];
    // SAFETY: `root` is NUL-terminated, the output buffer's length is passed along.
    unsafe { GetVolumeNameForVolumeMountPointW(PCWSTR(root.as_ptr()), &mut name) }.ok()?;
    // `\\?\Volume{GUID}\` names the volume's key.
    let volume = from_wide_string(&name);
    let guid = volume.find('{').and_then(|a| volume[a..].find('}').map(|b| &volume[a..=a + b]))?;
    Key::open_user(&format!(r"{BIT_BUCKET}\{guid}")).ok()
}

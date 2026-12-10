//! Ejecting a removable or optical drive (the drive letter's "Eject"): the volume is locked and dismounted, so no
//! program writes to it any more, then the medium is released and ejected (Microsoft's KB165721 sequence). A
//! USB stick can be pulled afterwards; a disc tray opens. Volumes in use cannot be locked: the error says so.

use super::util::{OwnedHandle, wide};
use crate::windows::util::WinIo;
use std::io;
use std::path::Path;
use std::time::Duration;
use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::core::PCWSTR;

const FSCTL_LOCK_VOLUME: u32 = 0x0009_0018;
const FSCTL_DISMOUNT_VOLUME: u32 = 0x0009_0020;
const IOCTL_STORAGE_MEDIA_REMOVAL: u32 = 0x002D_4804;
const IOCTL_STORAGE_EJECT_MEDIA: u32 = 0x002D_4808;

/// Ejects the drive whose root is `path` (`E:\`).
pub(super) fn eject(path: &Path) -> io::Result<()> {
    let letter =
        filemar_fs::path::DriveLetter::of(path).ok_or_else(|| io::Error::from(crate::PlatformError::NotADrive))?;
    let name = wide(format!(r"\\.\{letter}"));
    // SAFETY: `name` is NUL-terminated; the handle is closed by `OwnedHandle`.
    let handle = unsafe {
        CreateFileW(
            PCWSTR(name.as_ptr()),
            GENERIC_READ.0 | GENERIC_WRITE.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
    }
    .io()?;
    let handle = OwnedHandle(handle);
    // Open files keep the volume busy for a moment after they are closed: try a few times.
    let mut locked = Err(io::Error::other(""));
    for _ in 0..10 {
        locked = control(&handle, FSCTL_LOCK_VOLUME, None);
        if locked.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    locked.map_err(|_| io::Error::from(crate::PlatformError::DriveInUse))?;
    control(&handle, FSCTL_DISMOUNT_VOLUME, None)?;
    // PREVENT_MEDIA_REMOVAL { PreventMediaRemoval: FALSE }.
    let allow = [0u8];
    control(&handle, IOCTL_STORAGE_MEDIA_REMOVAL, Some(&allow))?;
    control(&handle, IOCTL_STORAGE_EJECT_MEDIA, None)
}

fn control(handle: &OwnedHandle, code: u32, input: Option<&[u8]>) -> io::Result<()> {
    let (ptr, len) = input.map_or((None, 0), |i| (Some(i.as_ptr().cast()), i.len() as u32));
    let mut returned = 0u32;
    // SAFETY: the handle is open; `ptr` and `len` describe the borrowed `input`, and `returned` is a valid out value.
    unsafe { DeviceIoControl(handle.0, code, ptr, len, None, 0, Some(&raw mut returned), None) }.io()?;
    Ok(())
}

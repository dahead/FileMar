//! Mounting, unmounting and ejecting volumes, through `NSWorkspace` and the system's `diskutil`, and hearing of
//! volumes that come and go.

use super::mounts::{self, Mount};
use super::plist::Plist;
use super::{MacPlatform, file_url};
use crate::PlatformError;
use crate::areas::Volumes;
use crate::types::{DevicePath, Volume};
use block2::RcBlock;
use filemar_fs::path::LocalPath;
use objc2::rc::autoreleasepool;
use objc2_app_kit::{
    NSWorkspace, NSWorkspaceDidMountNotification, NSWorkspaceDidRenameVolumeNotification,
    NSWorkspaceDidUnmountNotification,
};
use objc2_foundation::NSNotification;
use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::process::Command;
use std::ptr::NonNull;

const DISKUTIL: &str = "/usr/sbin/diskutil";
/// The small partition for starting a PC that disks carry beside their volume; the Finder does not show it either.
const EFI: &str = "EFI";

impl Volumes for MacPlatform {
    fn can_unmount(&self, path: &LocalPath) -> bool {
        mounts::mounts().iter().any(|mount| mount.point == path.as_path() && mount.browsable() && !mount.is_root())
    }

    fn unmount(&self, path: &LocalPath) -> io::Result<()> {
        diskutil(&[OsStr::new("unmount"), path.as_os_str()]).map(drop)
    }

    /// Those of external disks and disk images; the internal disk's other volumes are the system's own.
    fn mountable_volumes(&self) -> Vec<Volume> {
        let Ok(answer) = diskutil(&["list", "-plist", "external"].map(OsStr::new)) else { return Vec::new() };
        let Some(list) = Plist::parse(&answer) else { return Vec::new() };
        let mut found = Vec::new();
        for disk in list.get("AllDisksAndPartitions").map_or(&[][..], Plist::items) {
            for group in ["Partitions", "APFSVolumes"] {
                found.extend(disk.get(group).map_or(&[][..], Plist::items).iter().filter_map(mountable));
            }
        }
        found
    }

    fn mount(&self, device: &DevicePath) -> io::Result<LocalPath> {
        diskutil(&[OsStr::new("mount"), device.as_path().as_os_str()])?;
        let mounted = |mount: &Mount| DevicePath::of_mount_source(&mount.source).as_ref() == Some(device);
        let mount = mounts::mounts().into_iter().find(mounted);
        mount.map(|mount| LocalPath::from_system(mount.point)).ok_or_else(|| PlatformError::DeviceNotFound.into())
    }
}

/// The volume of a partition `diskutil` lists; `None` for one that is mounted, has no name (the container of other
/// volumes) or is not the user's.
fn mountable(partition: &Plist) -> Option<Volume> {
    let text = |key| partition.get(key).and_then(Plist::text).filter(|text| !text.is_empty());
    let name = text("VolumeName").filter(|&name| name != EFI)?;
    if text("MountPoint").is_some() || partition.get("Size").and_then(Plist::number) == Some(0) {
        return None;
    }
    let device = Path::new("/dev").join(text("DeviceIdentifier")?);
    Some(Volume { device: DevicePath::from_system(device), name: name.to_owned() })
}

fn diskutil(args: &[&OsStr]) -> io::Result<Vec<u8>> {
    let args: Vec<_> = args.iter().map(|&arg| arg.to_owned()).collect();
    crate::common::capture(Command::new(DISKUTIL), &args, None)
}

/// Unmounts the volume at `path` and ejects its disk, once none of its volumes is mounted any more.
pub(super) fn eject(path: &Path) -> io::Result<()> {
    autoreleasepool(|_| {
        let url = file_url::of(path)?;
        NSWorkspace::sharedWorkspace().unmountAndEjectDeviceAtURL_error(&url).map_err(|e| file_url::failure(&e))
    })
}

/// Calls `changed` whenever a volume is mounted, unmounted or renamed, for as long as the program runs.
pub(super) fn watch(changed: Box<dyn Fn() + Send>) {
    let block = RcBlock::new(move |_: NonNull<NSNotification>| changed());
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: constants of the framework.
    let names = unsafe {
        [NSWorkspaceDidMountNotification, NSWorkspaceDidUnmountNotification, NSWorkspaceDidRenameVolumeNotification]
    };
    for name in names {
        // SAFETY: the system posts these on the main thread only, so the block never runs twice at once.
        let observer = unsafe { center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block) };
        // Never removed: the observer lives as long as the program.
        std::mem::forget(observer);
    }
}

//! Cloud Files API sync roots: every client that uses the API (OneDrive, Nextcloud with virtual files, Google
//! Drive's mirrored folders, iCloud Drive, Dropbox, Box, …) registers its folders below
//! `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\SyncRootManager\<id>`: the folder per user in
//! `UserSyncRoots` (value name = the user's SID), the name in `DisplayNameResource`. The provider comes from the
//! id. Also Google Drive for desktop's streaming drive, a volume labeled "Google Drive" without sync attributes.
// TODO(phase 27): the registry layout was taken from the documentation; check it on real Windows.

use super::registry::Key;
use super::util::{from_wide_string, wide};
use filemar_core::cloud::{CloudFolder, CloudId, CloudProvider};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};
use windows::Win32::UI::Shell::SHLoadIndirectString;
use windows::core::PCWSTR;

const SYNC_ROOT_MANAGER: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\SyncRootManager";

/// The sync roots of the current user that exist.
pub fn sync_roots() -> Vec<CloudFolder> {
    let Ok(manager) = Key::open_machine(SYNC_ROOT_MANAGER) else { return Vec::new() };
    let Some(sid) = super::pipe_security::user_sid() else { return Vec::new() };
    let mut result = Vec::new();
    for id in manager.subkeys() {
        let Ok(root) = manager.open_sub(&id) else { continue };
        let Some(path) = root.open_sub("UserSyncRoots").ok().and_then(|u| u.string(&sid)) else { continue };
        let path = filemar_core::paths::trim_trailing_separator(Path::new(&path));
        if !path.is_dir() {
            continue;
        }
        let provider = CloudProvider::from_sync_root_id(&id);
        let name = root
            .string("DisplayNameResource")
            .and_then(|n| resolve(&n))
            .unwrap_or_else(|| path.file_name().map_or_else(|| id.clone(), |n| n.to_string_lossy().into_owned()));
        result.push(CloudFolder {
            provider,
            id: CloudId::new("syncroot", &id),
            account: name.clone(),
            name,
            path,
            sync_state: true,
        });
    }
    result
}

/// A display name that may be an indirect string (`@C:\…\client.dll,-101`).
fn resolve(name: &str) -> Option<String> {
    if !name.starts_with('@') {
        return Some(name.to_owned()).filter(|n| !n.is_empty());
    }
    let source = wide(name);
    let mut buf = [0u16; 260];
    // SAFETY: `source` is NUL-terminated; the buffer is written within its length.
    unsafe { SHLoadIndirectString(PCWSTR(source.as_ptr()), &mut buf, None) }.ok()?;
    Some(from_wide_string(&buf)).filter(|n| !n.is_empty())
}

/// Google Drive for desktop's streaming drive (`G:\`, labeled "Google Drive").
pub fn google_drive() -> Vec<CloudFolder> {
    /// `GetDriveTypeW`'s value for a fixed disk.
    const DRIVE_FIXED: u32 = 3;
    // SAFETY: plain call.
    let mask = unsafe { GetLogicalDrives() };
    let mut result = Vec::new();
    for (bit, letter) in ('A'..='Z').enumerate().skip(2) {
        if mask & (1 << bit) == 0 {
            continue;
        }
        let root = wide(format!("{letter}:\\"));
        // Google Drive's streaming drive is a fixed disk. Others are not asked: a mapped drive's label is a round
        // trip to its server (an SMB timeout when it is unreachable), an optical drive may spin up.
        // SAFETY: NUL-terminated root.
        if unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } != DRIVE_FIXED {
            continue;
        }
        let mut label = [0u16; 261];
        // SAFETY: NUL-terminated root, the buffer is written within its length.
        let ok = unsafe { GetVolumeInformationW(PCWSTR(root.as_ptr()), Some(&mut label), None, None, None, None) };
        if ok.is_ok() && from_wide_string(&label) == "Google Drive" {
            result.push(CloudFolder {
                provider: CloudProvider::GoogleDrive,
                id: CloudId::new("googledrive", &letter.to_string()),
                account: "Google Drive".into(),
                name: format!("Google Drive ({letter}:)"),
                path: PathBuf::from(format!("{letter}:\\")),
                sync_state: false,
            });
        }
    }
    result
}

/// Changes when a sync root was registered, changed or removed (the manager key's last write).
pub fn stamp() -> u64 {
    Key::open_machine(SYNC_ROOT_MANAGER)
        .ok()
        .and_then(|k| k.last_write())
        .map_or(0, |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime))
}

#[cfg(test)]
mod tests {
    #[test]
    fn reading_never_fails() {
        let _ = super::sync_roots();
        let _ = super::google_drive();
        assert_eq!(super::stamp(), super::stamp());
    }
}

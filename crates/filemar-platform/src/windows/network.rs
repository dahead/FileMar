//! Network drives and shares: "Connect to server" (SMB and WebDAV shares by UNC path, with or without a drive
//! letter, persistent on request), reconnecting a remembered drive and disconnecting a drive or share.

use super::util::wide;
use std::io;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{ERROR_CANCELLED, NO_ERROR, WIN32_ERROR};
use windows::Win32::NetworkManagement::WNet::{
    CONNECT_INTERACTIVE, CONNECT_TEMPORARY, CONNECT_UPDATE_PROFILE, NET_CONNECT_FLAGS, NETRESOURCEW, RESOURCETYPE_DISK,
    WNetAddConnection2W, WNetCancelConnection2W,
};
use windows::Win32::Storage::FileSystem::GetLogicalDrives;
use windows::core::{PCWSTR, PWSTR};

fn check(rc: WIN32_ERROR) -> io::Result<()> {
    match rc {
        NO_ERROR | ERROR_CANCELLED => Ok(()),
        rc => Err(io::Error::from_raw_os_error(rc.0 as i32)),
    }
}

/// `S:` of a drive root like `S:\`.
fn device(path: &Path) -> io::Result<Vec<u16>> {
    let text = path.to_string_lossy();
    let letter = text.chars().next().filter(|c| c.is_ascii_alphabetic() && text[1..].starts_with(':'));
    let letter = letter
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, filemar_i18n::t("connect.not_drive_letter")))?;
    Ok(wide(format!("{letter}:")))
}

/// Connects the share of `request` (SMB or WebDAV) and returns its folder: the drive root or the UNC path.
pub(super) fn connect(request: &crate::types::ConnectRequest) -> io::Result<PathBuf> {
    let unc = request.address.unc().ok_or_else(crate::common::unsupported)?;
    let mut remote = wide(&unc);
    let mut local = request.drive.map(|d| wide(format!("{d}:")));
    let resource = NETRESOURCEW {
        dwType: RESOURCETYPE_DISK,
        lpLocalName: local.as_mut().map_or(PWSTR::null(), |l| PWSTR(l.as_mut_ptr())),
        lpRemoteName: PWSTR(remote.as_mut_ptr()),
        ..Default::default()
    };
    let user = request.user.as_ref().map(|u| wide(u.as_str()));
    let password = wide(&request.password);
    let user = user.as_ref().map_or(PCWSTR::null(), |u| PCWSTR(u.as_ptr()));
    let password = if request.password.is_empty() { PCWSTR::null() } else { PCWSTR(password.as_ptr()) };
    let flags = if request.remember && request.drive.is_some() { CONNECT_UPDATE_PROFILE } else { CONNECT_TEMPORARY };
    // SAFETY: the strings outlive the call.
    check(unsafe { WNetAddConnection2W(&resource, password, user, flags) })?;
    Ok(match request.drive {
        Some(d) => PathBuf::from(format!("{d}:\\")),
        None => PathBuf::from(unc),
    })
}

/// Letters no drive uses, D to Z (A and B are the floppy drives', C the system's).
pub(super) fn free_drive_letters() -> Vec<char> {
    // SAFETY: plain call.
    let used = unsafe { GetLogicalDrives() };
    ('D'..='Z').filter(|&l| used & (1 << (l as u8 - b'A')) == 0).collect()
}

/// Connects the remembered drive `path` (`S:\`) to `remote` again; `interactive` lets the system ask for a
/// password.
pub(super) fn reconnect(path: &Path, remote: &str, interactive: bool) -> io::Result<()> {
    let mut local = device(path)?;
    let mut remote = wide(remote);
    let resource = NETRESOURCEW {
        dwType: RESOURCETYPE_DISK,
        lpLocalName: PWSTR(local.as_mut_ptr()),
        lpRemoteName: PWSTR(remote.as_mut_ptr()),
        ..Default::default()
    };
    let flags = if interactive { CONNECT_INTERACTIVE } else { NET_CONNECT_FLAGS(0) };
    // SAFETY: the strings outlive the call.
    check(unsafe { WNetAddConnection2W(&resource, PCWSTR::null(), PCWSTR::null(), flags) })
}

/// Disconnects the drive `path` (`S:\`) or the share `\\server\share` and forgets it.
pub(super) fn disconnect(path: &Path) -> io::Result<()> {
    let local = if path.to_string_lossy().starts_with(r"\\") { wide(path.as_os_str()) } else { device(path)? };
    // SAFETY: NUL-terminated name.
    check(unsafe { WNetCancelConnection2W(PCWSTR(local.as_ptr()), CONNECT_UPDATE_PROFILE, false) })
}

/// The disk shares of `server` (`\\server`), as folders named by the share (hidden `$` shares left out).
pub(crate) fn list_shares(
    server: &filemar_fs::path::ServerName,
    visit: &mut dyn FnMut(&std::ffi::OsStr, filemar_fs::listing::ItemMeta),
) -> io::Result<()> {
    use filemar_fs::listing::{ItemKind, ItemMeta};
    use windows::Win32::NetworkManagement::NetManagement::NetApiBufferFree;
    use windows::Win32::Storage::FileSystem::{NetShareEnum, SHARE_INFO_1, STYPE_DISKTREE, STYPE_MASK};
    const MAX_PREFERRED_LENGTH: u32 = u32::MAX;
    const NERR_SUCCESS: u32 = 0;
    let name = wide(format!(r"\\{server}"));
    let mut buffer: *mut u8 = std::ptr::null_mut();
    let (mut read, mut total) = (0u32, 0u32);
    // SAFETY: the out pointers are valid; on success the buffer holds `read` SHARE_INFO_1 entries and is freed below.
    let rc = unsafe {
        NetShareEnum(PCWSTR(name.as_ptr()), 1, &mut buffer, MAX_PREFERRED_LENGTH, &mut read, &mut total, None)
    };
    if rc != NERR_SUCCESS {
        return Err(io::Error::from_raw_os_error(rc as i32));
    }
    if !buffer.is_null() {
        // SAFETY: NetShareEnum returned `read` entries of level 1 at `buffer`.
        let shares = unsafe { std::slice::from_raw_parts(buffer as *const SHARE_INFO_1, read as usize) };
        for share in shares {
            if share.shi1_type.0 & STYPE_MASK.0 != STYPE_DISKTREE.0 {
                continue;
            }
            // SAFETY: shi1_netname is a NUL-terminated string inside the buffer.
            let Ok(share_name) = (unsafe { share.shi1_netname.to_string() }) else { continue };
            if share_name.ends_with('$') {
                continue;
            }
            visit(std::ffi::OsStr::new(&share_name), ItemMeta { kind: ItemKind::Folder, ..Default::default() });
        }
        // SAFETY: the buffer came from NetShareEnum.
        unsafe { NetApiBufferFree(Some(buffer as *const core::ffi::c_void)) };
    }
    Ok(())
}

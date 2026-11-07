//! Network drives: the system's "Map network drive" and "Disconnect network drive" dialogs, reconnecting a
//! remembered drive and disconnecting one.

use super::util::wide;
use std::io;
use std::path::Path;
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND, NO_ERROR, WIN32_ERROR};
use windows::Win32::NetworkManagement::WNet::{
    CONNECT_INTERACTIVE, CONNECT_UPDATE_PROFILE, NET_CONNECT_FLAGS, NETRESOURCEW, RESOURCETYPE_DISK,
    WNetAddConnection2W, WNetCancelConnection2W, WNetConnectionDialog, WNetDisconnectDialog,
};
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
    let letter = letter.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a drive letter"))?;
    Ok(wide(format!("{letter}:")))
}

/// The system dialog to map (`true`) or disconnect (`false`) a network drive; blocks until it closes.
pub fn dialog(map: bool) -> io::Result<()> {
    // SAFETY: plain calls; the dialogs run their own message loop.
    let rc = unsafe {
        if map {
            WNetConnectionDialog(HWND::default(), RESOURCETYPE_DISK.0)
        } else {
            WNetDisconnectDialog(None, RESOURCETYPE_DISK.0)
        }
    };
    // The dialogs return 0xFFFFFFFF when the user cancels.
    if rc.0 == u32::MAX { Ok(()) } else { check(rc) }
}

/// Connects the remembered drive `path` (`S:\`) to `remote` again; `interactive` lets the system ask for a
/// password.
pub fn reconnect(path: &Path, remote: &str, interactive: bool) -> io::Result<()> {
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

/// Disconnects the drive `path` (`S:\`) and forgets it.
pub fn disconnect(path: &Path) -> io::Result<()> {
    let local = device(path)?;
    // SAFETY: NUL-terminated name.
    check(unsafe { WNetCancelConnection2W(PCWSTR(local.as_ptr()), CONNECT_UPDATE_PROFILE, false) })
}

/// The disk shares of `server` (`\\server`), as folders named by the share (hidden `$` shares left out).
pub fn list_shares(
    server: &str,
    visit: &mut dyn FnMut(&std::ffi::OsStr, filemar_core::listing::ItemMeta),
) -> io::Result<()> {
    use filemar_core::listing::{ATTR_DIRECTORY, ItemMeta};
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
            visit(std::ffi::OsStr::new(&share_name), ItemMeta { attrs: ATTR_DIRECTORY, ..Default::default() });
        }
        // SAFETY: the buffer came from NetShareEnum.
        unsafe { NetApiBufferFree(Some(buffer as *const core::ffi::c_void)) };
    }
    Ok(())
}

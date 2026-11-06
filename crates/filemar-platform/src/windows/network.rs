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

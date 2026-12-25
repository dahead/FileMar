//! Network drives and shares: "Connect to server" (SMB and WebDAV shares by UNC path, with or without a drive
//! letter, persistent on request), reconnecting a remembered drive and disconnecting a drive or share.

use super::util::WideString;
use crate::types::{Credentials, Interaction, NetworkSource};
use filemar_fs::path::{DriveLetter, LocalPath, ServerName, UncPath};
use filemar_fs::server::{ShareName, ShareServer};
use std::io;
use std::path::Path;
use windows::Win32::Foundation::{ERROR_CANCELLED, NO_ERROR, WIN32_ERROR};
use windows::Win32::NetworkManagement::WNet::{
    CONNECT_INTERACTIVE, CONNECT_TEMPORARY, CONNECT_UPDATE_PROFILE, NET_CONNECT_FLAGS, NETRESOURCEW, RESOURCETYPE_ANY,
    RESOURCETYPE_DISK, WNetAddConnection2W, WNetCancelConnection2W,
};
use windows::Win32::Storage::FileSystem::GetLogicalDrives;
use windows::core::{PCWSTR, PWSTR};

fn check(rc: WIN32_ERROR) -> io::Result<()> {
    match rc {
        NO_ERROR | ERROR_CANCELLED => Ok(()),
        rc => Err(io::Error::from_raw_os_error(rc.0 as i32)),
    }
}

/// Connects the share of `request` (SMB or WebDAV) and returns its folder: the drive root or the UNC path.
pub(super) fn connect(request: &crate::types::ConnectRequest) -> io::Result<LocalPath> {
    let unc = request.address.unc().ok_or_else(crate::common::unsupported)?;
    let mut remote = WideString::new(unc.to_string())?;
    let mut local = request.drive.map(|d| WideString::new(d.letter.device())).transpose()?;
    let resource = NETRESOURCEW {
        dwType: RESOURCETYPE_DISK,
        lpLocalName: local.as_mut().map_or(PWSTR::null(), |l| l.as_pwstr()),
        lpRemoteName: remote.as_pwstr(),
        ..Default::default()
    };
    let flags = if request.drive.is_some_and(|d| d.persistent) { CONNECT_UPDATE_PROFILE } else { CONNECT_TEMPORARY };
    log_in(&resource, &request.credentials, flags)?;
    Ok(match request.drive {
        Some(d) => d.letter.root(),
        None => unc.local_path(),
    })
}

/// Connects `resource`, whose names outlive the call, with `credentials`.
fn log_in(resource: &NETRESOURCEW, credentials: &Credentials, flags: NET_CONNECT_FLAGS) -> io::Result<()> {
    let user = credentials.user().map(|u| WideString::new(u.as_str())).transpose()?;
    let password = credentials.password().map(|p| WideString::new(p.expose())).transpose()?;
    let user = user.as_ref().map_or(PCWSTR::null(), |u| u.as_pcwstr());
    let password = password.as_ref().map_or(PCWSTR::null(), |p| p.as_pcwstr());
    // SAFETY: the strings are `WideString`s and outlive the call.
    check(unsafe { WNetAddConnection2W(resource, password, user, flags) })
}

/// The share every server has for questions to itself; logging in to it is logging in to the server.
const SERVER_QUESTIONS: &str = "IPC$";

/// The disk shares of `server`, logged in to with `credentials` first if there are any.
pub(super) fn share_names(server: &ShareServer, credentials: &Credentials) -> io::Result<Vec<ShareName>> {
    let name = ServerName::new(server.host().as_str()).ok_or(io::ErrorKind::InvalidInput)?;
    let credentials = match (credentials, server.user()) {
        (Credentials::Default, Some(user)) => &Credentials::User { name: user.clone(), password: None },
        (given, _) => given,
    };
    if *credentials != Credentials::Default {
        let mut remote = WideString::new(format!(r"\\{name}\{SERVER_QUESTIONS}"))?;
        let resource = NETRESOURCEW { dwType: RESOURCETYPE_ANY, lpRemoteName: remote.as_pwstr(), ..Default::default() };
        log_in(&resource, credentials, CONNECT_TEMPORARY)?;
    }
    let mut names = Vec::new();
    list_shares(&name, &mut |share, _| names.extend(share.to_str().and_then(ShareName::new)))?;
    Ok(names)
}

/// Letters no drive uses, of those a connection may take.
pub(super) fn free_drive_letters() -> Vec<DriveLetter> {
    // SAFETY: plain call.
    let used = unsafe { GetLogicalDrives() };
    DriveLetter::for_connections().filter(|l| used & l.bit() == 0).collect()
}

/// Connects a remembered drive to its share again.
pub(super) fn reconnect(source: &NetworkSource, interaction: Interaction) -> io::Result<()> {
    let NetworkSource::Drive { letter, share } = source else { return Err(crate::common::unsupported()) };
    let mut local = WideString::new(letter.device())?;
    let mut remote = WideString::new(share.to_string())?;
    let resource = NETRESOURCEW {
        dwType: RESOURCETYPE_DISK,
        lpLocalName: local.as_pwstr(),
        lpRemoteName: remote.as_pwstr(),
        ..Default::default()
    };
    let flags = match interaction {
        Interaction::MayAsk => CONNECT_INTERACTIVE,
        Interaction::Silent => NET_CONNECT_FLAGS(0),
    };
    // SAFETY: the strings are `WideString`s and outlive the call.
    check(unsafe { WNetAddConnection2W(&resource, PCWSTR::null(), PCWSTR::null(), flags) })
}

/// Disconnects the drive `path` (`S:\`) or the share `\\server\share` and forgets it.
pub(super) fn disconnect(path: &Path) -> io::Result<()> {
    let local = match (UncPath::of(path), DriveLetter::of(path)) {
        (Some(share), _) => WideString::new(share.to_string())?,
        (None, Some(letter)) => WideString::new(letter.device())?,
        (None, None) => {
            return Err(crate::PlatformError::NotDriveLetter.into());
        }
    };
    // SAFETY: `local` is a `WideString`.
    check(unsafe { WNetCancelConnection2W(local.as_pcwstr(), CONNECT_UPDATE_PROFILE, false) })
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
    let name = WideString::new(format!(r"\\{server}"))?;
    let mut buffer: *mut u8 = std::ptr::null_mut();
    let (mut read, mut total) = (0u32, 0u32);
    // SAFETY: `name` is a `WideString`, the out pointers are valid; on success the buffer holds `read` SHARE_INFO_1 entries and is freed below.
    let rc =
        unsafe { NetShareEnum(name.as_pcwstr(), 1, &mut buffer, MAX_PREFERRED_LENGTH, &mut read, &mut total, None) };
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

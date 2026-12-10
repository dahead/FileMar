//! File details for the properties dialog: owner and access control list, the version resource of programs and
//! libraries, and the Authenticode signature (checked offline: no revocation lookups, cached URLs only).

use super::util::{KernelPath, WideString};
use crate::types::{AccessEntry, AccessRights, Ace, FileDetails, Signature, VersionField};
use filemar_fs::listing::Owner;
use std::path::Path;
use windows::Win32::Foundation::{HLOCAL, HWND, LocalFree, TRUST_E_NOSIGNATURE, TRUST_E_PROVIDER_UNKNOWN};
use windows::Win32::Security::Authorization::{GetNamedSecurityInfoW, SE_FILE_OBJECT};
use windows::Win32::Security::Cryptography::{CERT_NAME_SIMPLE_DISPLAY_TYPE, CertGetNameStringW};
use windows::Win32::Security::WinTrust::{
    WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO,
    WTD_CACHE_ONLY_URL_RETRIEVAL, WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY,
    WTD_UI_NONE, WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData, WinVerifyTrust,
};
use windows::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, ACL_SIZE_INFORMATION, AclSizeInformation, DACL_SECURITY_INFORMATION, GetAce,
    GetAclInformation, INHERITED_ACE, LookupAccountSidW, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
    SID_NAME_USE,
};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
};
use windows::core::{PCWSTR, PWSTR};

/// File types that can carry an Authenticode signature.
const SIGNABLE: &[&str] =
    &["exe", "dll", "sys", "msi", "msix", "appx", "cab", "cat", "ocx", "ps1", "psm1", "psd1", "vbs", "js", "wsf"];

pub(super) fn file_details(path: &Path) -> FileDetails {
    let mut details = FileDetails::default();
    security(path, &mut details);
    details.version = version(path);
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if SIGNABLE.contains(&ext.as_str()) {
        details.signature = Some(signature(path));
    }
    details
}

// ---- Owner and access control list ---------------------------------------------------------------------------

fn security(path: &Path, details: &mut FileDetails) {
    let Ok(name) = KernelPath::new(path) else { return };
    let mut owner = PSID::default();
    let mut dacl: *mut ACL = std::ptr::null_mut();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `name` is a `KernelPath`, the out pointers are valid; the descriptor (which owns `owner` and `dacl`) is freed with LocalFree below.
    let error = unsafe {
        GetNamedSecurityInfoW(
            name.as_pcwstr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            Some(&mut dacl),
            None,
            &mut descriptor,
        )
    };
    if error.is_err() {
        return;
    }
    details.owner = account_name(owner).map(Owner::Name);
    if !dacl.is_null() {
        details.access = access_entries(dacl);
    }
    // SAFETY: the descriptor was allocated by GetNamedSecurityInfoW.
    unsafe { LocalFree(Some(HLOCAL(descriptor.0))) };
}

fn access_entries(dacl: *const ACL) -> Vec<AccessEntry> {
    let mut info = ACL_SIZE_INFORMATION::default();
    let size = size_of::<ACL_SIZE_INFORMATION>() as u32;
    // SAFETY: `info` is large enough for the requested information class.
    if unsafe { GetAclInformation(dacl, (&raw mut info).cast(), size, AclSizeInformation) }.is_err() {
        return Vec::new();
    }
    let mut entries = Vec::with_capacity(info.AceCount as usize);
    for index in 0..info.AceCount {
        let mut ace: *mut core::ffi::c_void = std::ptr::null_mut();
        // SAFETY: index < AceCount; the ACE stays valid as long as the descriptor.
        if unsafe { GetAce(dacl, index, &mut ace) }.is_err() || ace.is_null() {
            continue;
        }
        // SAFETY: every ACE starts with an ACE_HEADER.
        let header = unsafe { &*(ace as *const ACE_HEADER) };
        let ace_kind = match header.AceType {
            0 => Ace::Allow, // ACCESS_ALLOWED_ACE_TYPE
            1 => Ace::Deny,  // ACCESS_DENIED_ACE_TYPE
            _ => continue,
        };
        // SAFETY: allowed and denied ACEs share the ACCESS_ALLOWED_ACE layout; the SID starts at SidStart.
        let (mask, sid) = unsafe {
            let ace = &*(ace as *const ACCESS_ALLOWED_ACE);
            (ace.Mask, PSID((&raw const ace.SidStart).cast_mut().cast()))
        };
        let Some(account) = account_name(sid) else { continue };
        let inherited = u32::from(header.AceFlags) & INHERITED_ACE.0 != 0;
        entries.push(AccessEntry { account, rights: rights_of(mask), ace: ace_kind, inherited });
    }
    entries
}

/// The rights of an access mask, as Explorer's security tab groups them.
fn rights_of(mask: u32) -> AccessRights {
    const FULL: u32 = 0x001F_01FF;
    const MODIFY: u32 = 0x0013_01BF;
    const READ_EXECUTE: u32 = 0x0012_00A9;
    const READ: u32 = 0x0012_0089;
    const WRITE: u32 = 0x0010_0116;
    const GENERIC_ALL: u32 = 0x1000_0000;
    match mask {
        m if m & FULL == FULL || m & GENERIC_ALL != 0 => AccessRights::FullControl,
        m if m & MODIFY == MODIFY => AccessRights::Modify,
        m if m & READ_EXECUTE == READ_EXECUTE => AccessRights::ReadExecute,
        m if m & READ == READ => AccessRights::Read,
        m if m & WRITE == WRITE => AccessRights::Write,
        _ => AccessRights::Special,
    }
}

/// `DOMAIN\name` of a SID (`name` alone for built-in accounts).
fn account_name(sid: PSID) -> Option<String> {
    if sid.0.is_null() {
        return None;
    }
    let mut name = [0u16; 256];
    let mut domain = [0u16; 256];
    let (mut name_len, mut domain_len) = (name.len() as u32, domain.len() as u32);
    let mut kind = SID_NAME_USE::default();
    // SAFETY: buffers and their lengths match.
    unsafe {
        LookupAccountSidW(
            PCWSTR::null(),
            sid,
            Some(PWSTR(name.as_mut_ptr())),
            &mut name_len,
            Some(PWSTR(domain.as_mut_ptr())),
            &mut domain_len,
            &mut kind,
        )
    }
    .ok()?;
    let name = String::from_utf16_lossy(&name[..name_len as usize]);
    let domain = String::from_utf16_lossy(&domain[..domain_len as usize]);
    Some(if domain.is_empty() || domain == "BUILTIN" || domain == "NT AUTHORITY" {
        name
    } else {
        format!("{domain}\\{name}")
    })
}

// ---- Version resource ----------------------------------------------------------------------------------------

fn version(path: &Path) -> Vec<(VersionField, String)> {
    let Ok(name) = KernelPath::new(path) else { return Vec::new() };
    // SAFETY: plain call with a `KernelPath`.
    let size = unsafe { GetFileVersionInfoSizeW(name.as_pcwstr(), None) };
    if size == 0 {
        return Vec::new();
    }
    let mut data = vec![0u8; size as usize];
    // SAFETY: `data` has the size the system asked for.
    if unsafe { GetFileVersionInfoW(name.as_pcwstr(), None, size, data.as_mut_ptr().cast()) }.is_err() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let strings = [
        (VersionField::FileDescription, "FileDescription"),
        (VersionField::Product, "ProductName"),
        (VersionField::Company, "CompanyName"),
        (VersionField::Copyright, "LegalCopyright"),
    ];
    let translation = query(&data, "\\VarFileInfo\\Translation")
        .filter(|b| b.len() >= 4)
        .map(|b| (u16::from_le_bytes([b[0], b[1]]), u16::from_le_bytes([b[2], b[3]])))
        .unwrap_or((0x0409, 0x04B0));
    if let Some(fixed) = query(&data, "\\").filter(|b| b.len() >= size_of::<VS_FIXEDFILEINFO>()) {
        // SAFETY: the root block is a VS_FIXEDFILEINFO (length checked); read unaligned.
        let info = unsafe { std::ptr::read_unaligned(fixed.as_ptr() as *const VS_FIXEDFILEINFO) };
        let v = |ms: u32, ls: u32| format!("{}.{}.{}.{}", ms >> 16, ms & 0xFFFF, ls >> 16, ls & 0xFFFF);
        out.push((VersionField::FileVersion, v(info.dwFileVersionMS, info.dwFileVersionLS)));
        out.push((VersionField::ProductVersion, v(info.dwProductVersionMS, info.dwProductVersionLS)));
    }
    for (label, key) in strings {
        let block = format!("\\StringFileInfo\\{:04x}{:04x}\\{key}", translation.0, translation.1);
        if let Some(bytes) = query(&data, &block) {
            let units: Vec<u16> =
                bytes.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|&u| u != 0).collect();
            let text = String::from_utf16_lossy(&units).trim().to_owned();
            if !text.is_empty() {
                out.push((label, text));
            }
        }
    }
    out
}

/// A value of the version resource as bytes (strings: UTF-16 units including the NUL).
fn query<'a>(data: &'a [u8], block: &str) -> Option<&'a [u8]> {
    let sub = WideString::new(block).ok()?;
    let mut ptr: *mut core::ffi::c_void = std::ptr::null_mut();
    let mut len = 0u32;
    // SAFETY: `data` is a version resource and `sub` a `WideString`; the result points into `data`.
    let ok = unsafe { VerQueryValueW(data.as_ptr().cast(), sub.as_pcwstr(), &mut ptr, &mut len) }.as_bool();
    if !ok || ptr.is_null() || len == 0 {
        return None;
    }
    // String values report their length in characters, the others in bytes.
    let bytes = if block.starts_with("\\StringFileInfo") { len as usize * 2 } else { len as usize };
    let start = ptr as usize - data.as_ptr() as usize;
    data.get(start..start + bytes)
}

// ---- Authenticode ----------------------------------------------------------------------------------------------

fn signature(path: &Path) -> Signature {
    let name = match KernelPath::new(path) {
        Ok(name) => name,
        Err(e) => return Signature::Invalid(e.to_string()),
    };
    let mut file = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: name.as_pcwstr(),
        ..Default::default()
    };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut file },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL,
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: `data` and `file` outlive both calls; the state is closed again below.
    let status = unsafe { WinVerifyTrust(HWND::default(), &mut action, (&raw mut data).cast()) };
    let signer = signer_name(&data);
    data.dwStateAction = WTD_STATEACTION_CLOSE;
    // SAFETY: closes the state opened by the verification.
    unsafe { WinVerifyTrust(HWND::default(), &mut action, (&raw mut data).cast()) };
    let code = windows::core::HRESULT(status);
    match code {
        c if c.is_ok() => Signature::Valid(signer.unwrap_or_default()),
        c if c == TRUST_E_NOSIGNATURE || c == TRUST_E_PROVIDER_UNKNOWN => Signature::Unsigned,
        c => Signature::Invalid(windows::core::Error::from_hresult(c).message()),
    }
}

/// The signer's display name from the verification state.
fn signer_name(data: &WINTRUST_DATA) -> Option<String> {
    if data.hWVTStateData.is_invalid() {
        return None;
    }
    // SAFETY: the state data is valid until it is closed; every pointer is checked before use.
    unsafe {
        let provider = WTHelperProvDataFromStateData(data.hWVTStateData);
        if provider.is_null() {
            return None;
        }
        let signer = WTHelperGetProvSignerFromChain(provider, 0, false, 0);
        if signer.is_null() || (*signer).csCertChain == 0 || (*signer).pasCertChain.is_null() {
            return None;
        }
        let cert = (*(*signer).pasCertChain).pCert;
        if cert.is_null() {
            return None;
        }
        let mut buf = [0u16; 256];
        let len = CertGetNameStringW(cert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, None, Some(&mut buf));
        (len > 1).then(|| String::from_utf16_lossy(&buf[..len as usize - 1]))
    }
}

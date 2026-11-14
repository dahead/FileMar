//! Stored secrets on Windows: generic credentials of the Credential Manager (Control Panel → Credential Manager →
//! Windows Credentials), kept for this user on this computer. The target name is the secret's name, the user name
//! "filemar"; the blob holds the secret as UTF-8 (at most `CRED_MAX_CREDENTIAL_BLOB_SIZE`, 2560 bytes).

use super::util::wide;
use filemar_core::secret::Secret;
use std::io;
use windows::Win32::Foundation::ERROR_NOT_FOUND;
use windows::Win32::Security::Credentials::{
    CRED_FLAGS, CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW,
    CredFree, CredReadW, CredWriteW,
};
use windows::core::{PCWSTR, PWSTR};

fn not_found(e: &windows::core::Error) -> bool {
    e.code() == ERROR_NOT_FOUND.to_hresult()
}

pub fn set(name: &str, secret: &str) -> io::Result<()> {
    if secret.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "the secret is too long for the Credential Manager"));
    }
    let (mut target, mut user) = (wide(name), wide("filemar"));
    let credential = CREDENTIALW {
        Flags: CRED_FLAGS(0),
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_mut_ptr()),
        CredentialBlobSize: secret.len() as u32,
        CredentialBlob: secret.as_ptr().cast_mut(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        UserName: PWSTR(user.as_mut_ptr()),
        ..CREDENTIALW::default()
    };
    // SAFETY: every pointer in `credential` points into `target`, `user` or `secret`, alive for the call; the
    // blob is only read.
    unsafe { CredWriteW(&credential, 0) }.map_err(io::Error::from)
}

pub fn get(name: &str) -> io::Result<Option<Secret>> {
    let target = wide(name);
    let mut credential: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: `target` is NUL-terminated and alive for the call; `credential` receives a block freed below.
    match unsafe { CredReadW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None, &mut credential) } {
        Err(e) if not_found(&e) => return Ok(None),
        Err(e) => return Err(e.into()),
        Ok(()) if credential.is_null() => return Ok(None),
        Ok(()) => {}
    }
    // SAFETY: a credential CredReadW returned: its blob holds `CredentialBlobSize` bytes until CredFree. The bytes
    // are overwritten before the block is freed.
    unsafe {
        let (ptr, len) = ((*credential).CredentialBlob, (*credential).CredentialBlobSize as usize);
        // An empty blob may come as a null pointer, which a slice must not have.
        let blob: &mut [u8] =
            if ptr.is_null() || len == 0 { &mut [] } else { std::slice::from_raw_parts_mut(ptr, len) };
        let text = std::str::from_utf8(blob).map(Secret::new);
        blob.fill(0);
        CredFree(credential.cast());
        text.map(Some).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "the stored secret is no text"))
    }
}

pub fn delete(name: &str) -> io::Result<()> {
    let target = wide(name);
    // SAFETY: `target` is NUL-terminated and alive for the call.
    match unsafe { CredDeleteW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None) } {
        Err(e) if not_found(&e) => Ok(()),
        result => result.map_err(io::Error::from),
    }
}

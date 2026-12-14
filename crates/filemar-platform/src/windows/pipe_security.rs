//! Who may use filemar's named pipes: the user of this process alone. A pipe is created with this user as its
//! owner and a DACL that grants only this user, and a client accepts a pipe only when this user owns it – another
//! user on the same machine (a terminal server) can neither connect to our pipes nor stand in for them. A process
//! with administrator rights labels its pipes with high integrity, so the same user's processes without those rights
//! cannot write to them: they cannot have it open or run anything with its rights.

use super::util::{OwnedHandle, WideString, WinIo};
use std::io;
use std::sync::OnceLock;
use windows::Win32::Foundation::{HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1,
    SE_KERNEL_OBJECT,
};
use windows::Win32::Security::{
    EqualSid, GetLengthSid, GetTokenInformation, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
    SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenSessionId, TokenUser,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::PWSTR;

/// The user of this process (its SID as bytes and as text), its logon session and whether it runs with
/// administrator rights.
struct Identity {
    sid: Vec<u8>,
    text: String,
    session: u32,
    elevated: bool,
}

fn identity() -> io::Result<&'static Identity> {
    // Read on first use; the user's identity does not change while filemar runs.
    static IDENTITY: OnceLock<Result<Identity, String>> = OnceLock::new();
    IDENTITY
        .get_or_init(|| read_identity().map_err(|e| e.to_string()))
        .as_ref()
        .map_err(|e| io::Error::other(e.clone()))
}

fn read_identity() -> io::Result<Identity> {
    let mut token = HANDLE::default();
    // SAFETY: the pseudo handle of this process needs no closing; `token` is closed by `OwnedHandle`.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.io()?;
    let token = OwnedHandle(token);
    let mut buf = vec![0u64; 16];
    let mut len = 0u32;
    // SAFETY: `buf` (u64 for TOKEN_USER's alignment) holds `len` bytes; the call fails if it is too small.
    unsafe { GetTokenInformation(token.0, TokenUser, Some(buf.as_mut_ptr().cast()), (buf.len() * 8) as u32, &mut len) }
        .io()?;
    // SAFETY: the call filled a TOKEN_USER whose SID points into `buf`.
    let user = unsafe { &*buf.as_ptr().cast::<TOKEN_USER>() }.User.Sid;
    // SAFETY: `user` is a valid SID of `GetLengthSid` bytes.
    let sid = unsafe { std::slice::from_raw_parts(user.0 as *const u8, GetLengthSid(user) as usize) }.to_vec();
    let mut text = PWSTR::null();
    // SAFETY: `text` receives a LocalAlloc'd string, freed below.
    unsafe { ConvertSidToStringSidW(user, &mut text) }.io()?;
    // SAFETY: a NUL-terminated string from the call above.
    let string = unsafe { text.to_string() }.map_err(io::Error::other);
    // SAFETY: allocated by `ConvertSidToStringSidW`.
    unsafe { LocalFree(Some(HLOCAL(text.0.cast()))) };
    let mut session = 0u32;
    // SAFETY: TokenSessionId is one u32.
    unsafe { GetTokenInformation(token.0, TokenSessionId, Some((&raw mut session).cast()), 4, &mut len) }.io()?;
    Ok(Identity { sid, text: string?, session, elevated: super::shell::is_elevated() })
}

/// `\\.\pipe\<app>-<SID>-<name>`: each user has names of their own, so users never meet in one name by chance.
pub(crate) fn pipe_name(name: &str) -> io::Result<WideString> {
    WideString::new(format!(r"\\.\pipe\{}-{}-{name}", filemar_core::APP_NAME, identity()?.text))
}

/// The SID of this process's user as text (`S-1-5-21-…`).
pub(crate) fn user_sid() -> Option<String> {
    identity().ok().map(|id| id.text.clone())
}

/// The Windows session (an RDP session or the console) of this process.
pub(super) fn session() -> u32 {
    identity().map_or(0, |id| id.session)
}

/// This process runs with administrator rights.
pub(super) fn elevated() -> bool {
    identity().is_ok_and(|id| id.elevated)
}

/// A security descriptor for new pipes: owner and only grantee is this user.
pub(crate) struct PipeSecurity(PSECURITY_DESCRIPTOR);

// SAFETY: the descriptor is read-only after creation and freed once, in `drop`.
unsafe impl Send for PipeSecurity {}
// SAFETY: the descriptor is never written after creation, so threads may read it at the same time.
unsafe impl Sync for PipeSecurity {}

impl PipeSecurity {
    pub(super) fn new() -> io::Result<PipeSecurity> {
        let own = identity()?;
        let sid = &own.text;
        // Protected DACL (no inherited entries), full access for this user only; with administrator rights a high
        // integrity label that keeps processes of lower integrity from writing (no write up).
        let label = if own.elevated { "S:(ML;;NW;;;HI)" } else { "" };
        let sddl = WideString::new(format!("O:{sid}D:P(A;;GA;;;{sid}){label}"))?;
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: `sddl` is a `WideString`; the descriptor is LocalAlloc'd and freed in `drop`.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_pcwstr(),
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
        }
        .io()?;
        Ok(PipeSecurity(descriptor))
    }

    /// Attributes for `CreateNamedPipeW`; valid while `self` lives.
    pub(super) fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.0.0,
            bInheritHandle: false.into(),
        }
    }
}

impl Drop for PipeSecurity {
    fn drop(&mut self) {
        // SAFETY: allocated by `ConvertStringSecurityDescriptorToSecurityDescriptorW`.
        unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
    }
}

/// Whether this user owns the pipe behind `handle` (a client's end). Somebody else's pipe of our name is refused:
/// only an administrator could give it our user as owner.
pub(crate) fn owned_by_this_user(handle: HANDLE) -> io::Result<bool> {
    let own = identity()?;
    let (mut owner, mut descriptor) = (PSID::default(), PSECURITY_DESCRIPTOR::default());
    // SAFETY: `owner` points into `descriptor`, which is LocalAlloc'd and freed below.
    let result = unsafe {
        GetSecurityInfo(
            handle,
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            None,
            None,
            Some(&mut descriptor),
        )
    };
    result.ok().io()?;
    // SAFETY: both are valid SIDs; `own.sid` lives in a static.
    let same = unsafe { EqualSid(owner, PSID(own.sid.as_ptr() as *mut _)) }.is_ok();
    // SAFETY: allocated by `GetSecurityInfo`.
    unsafe { LocalFree(Some(HLOCAL(descriptor.0))) };
    Ok(same)
}

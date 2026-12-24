//! User and group names from macOS' directory service, which `/etc/passwd` holds only the system's own accounts of;
//! accounts it does not know show their number.

use crate::unix::details::Accounts;
use filemar_fs::listing::Owner;
use std::ffi::{CStr, c_char};
use std::mem::MaybeUninit;

/// Room for the texts of one account (name, folder, shell, members); `sysconf` suggests 4 KB.
const ENTRY_BYTES: usize = 16 << 10;

pub(super) struct DirectoryService;

impl Accounts for DirectoryService {
    fn user(&self, uid: u32) -> Owner {
        let mut texts = [0 as c_char; ENTRY_BYTES];
        let mut entry = MaybeUninit::<libc::passwd>::uninit();
        let mut found = std::ptr::null_mut();
        // SAFETY: every pointer is to a live local, and the length is that of `texts`.
        let error = unsafe { libc::getpwuid_r(uid, entry.as_mut_ptr(), texts.as_mut_ptr(), texts.len(), &mut found) };
        if error != 0 || found.is_null() {
            return Owner::Id(uid);
        }
        // SAFETY: the call succeeded, so `found` points to `entry`, filled, whose name lies in `texts`.
        named(unsafe { CStr::from_ptr((*found).pw_name) }, uid)
    }

    fn group(&self, gid: u32) -> Owner {
        let mut texts = [0 as c_char; ENTRY_BYTES];
        let mut entry = MaybeUninit::<libc::group>::uninit();
        let mut found = std::ptr::null_mut();
        // SAFETY: every pointer is to a live local, and the length is that of `texts`.
        let error = unsafe { libc::getgrgid_r(gid, entry.as_mut_ptr(), texts.as_mut_ptr(), texts.len(), &mut found) };
        if error != 0 || found.is_null() {
            return Owner::Id(gid);
        }
        // SAFETY: the call succeeded, so `found` points to `entry`, filled, whose name lies in `texts`.
        named(unsafe { CStr::from_ptr((*found).gr_name) }, gid)
    }
}

/// The account called `name`, or by its number `id` when the name is empty.
fn named(name: &CStr, id: u32) -> Owner {
    if name.is_empty() { Owner::Id(id) } else { Owner::Name(name.to_string_lossy().into_owned()) }
}

//! "Connect to server" on macOS: the system's NetFS framework mounts an SMB or WebDAV share below `/Volumes`, like
//! the Finder does.

use crate::PlatformError;
use crate::types::{ConnectRequest, Credentials};
use filemar_fs::path::LocalPath;
use filemar_fs::server::{Scheme, Secret, ServerAddress, UserName};
use objc2::rc::{Retained, autoreleasepool};
use objc2_foundation::{NSArray, NSMutableDictionary, NSNumber, NSString, NSURL, NSURLComponents};
use std::ffi::c_int;
use std::io;
use std::ptr;

/// The schemes [`url_scheme`] knows.
pub(super) const SCHEMES: &[Scheme] = &[Scheme::Smb, Scheme::Dav, Scheme::Davs];

/// The option for opening the session that says whether the system may ask the user (`kNAUIOptionKey`), and its value
/// for "never" (`kNAUIOptionNoUI`).
const ASKING: &str = "UIOption";
const NEVER_ASK: &str = "NoUI";
/// The user closed the system's login window (`userCanceledErr`).
const USER_CANCELED: c_int = -128;

// Core Foundation's URLs, strings, arrays and dictionaries are the same objects as Foundation's.
#[link(name = "NetFS", kind = "framework")]
unsafe extern "C" {
    fn NetFSMountURLSync(
        url: *const NSURL,
        mount_path: *const NSURL,
        user: *const NSString,
        password: *const NSString,
        open_options: *const NSMutableDictionary<NSString, NSString>,
        mount_options: *const NSMutableDictionary<NSString, NSString>,
        mount_points: *mut *mut NSArray<NSString>,
    ) -> c_int;
}

/// Mounts the share of `request` and returns the folder it appears in. Without a user and a password the system takes
/// them from the keychain, or asks the user in a window of its own.
pub(super) fn connect(request: &ConnectRequest) -> io::Result<LocalPath> {
    autoreleasepool(|_| {
        let url = url(&request.address)?;
        let text = |text: &str| NSString::from_str(text);
        // A user typed into the address (`smb://alice@server`) counts when the user field is empty.
        let user = request.credentials.user().or(request.address.server.user.as_ref());
        let user = user.map(|user| text(UserName::as_str(user)));
        let password = request.credentials.password().map(|password| text(Secret::expose(password)));
        let options = NSMutableDictionary::<NSString, NSString>::new();
        match &request.credentials {
            Credentials::Default | Credentials::User { password: None, .. } => {}
            // A wrong password comes back to filemar's own dialog.
            Credentials::User { password: Some(_), .. } | Credentials::Password(_) => {
                options.insert(&*text(ASKING), &*text(NEVER_ASK));
            }
        }
        let pointer = |text: &Option<Retained<NSString>>| text.as_ref().map_or(ptr::null(), Retained::as_ptr);
        let mut points = ptr::null_mut();
        // SAFETY: every object outlives the call; no mount path, user, password or mount options may be null.
        let status = unsafe {
            NetFSMountURLSync(
                Retained::as_ptr(&url),
                ptr::null(),
                pointer(&user),
                pointer(&password),
                Retained::as_ptr(&options),
                ptr::null(),
                &mut points,
            )
        };
        // SAFETY: the array, if there is one, belongs to the caller.
        let points = unsafe { Retained::from_raw(points) };
        let folder = points.and_then(|points| points.firstObject()).map(|point| point.to_string());
        match (status, folder) {
            // A share that is mounted already is told as an error, but with its folder.
            (0 | libc::EEXIST, Some(folder)) => Ok(LocalPath::from_system(folder)),
            (0, None) => Err(PlatformError::ShareNotLocal.into()),
            (status, _) => Err(failure(status)),
        }
    })
}

fn failure(status: c_int) -> io::Error {
    match status {
        libc::EAUTH | libc::EACCES | libc::EPERM => PlatformError::WrongLogin.into(),
        libc::ETIMEDOUT | libc::EHOSTUNREACH | libc::EHOSTDOWN => PlatformError::ServerNoAnswer.into(),
        USER_CANCELED => io::Error::from_raw_os_error(libc::ECANCELED),
        errno if errno > 0 => io::Error::from_raw_os_error(errno),
        // The framework's own numbers say nothing to a user.
        _ => PlatformError::MountFailed(None).into(),
    }
}

/// The address as the system takes it, without its user.
fn url(address: &ServerAddress) -> io::Result<Retained<NSURL>> {
    let scheme = url_scheme(address.server.scheme).ok_or_else(crate::common::unsupported)?;
    let parts = NSURLComponents::new();
    parts.setScheme(Some(&NSString::from_str(scheme)));
    parts.setHost(Some(&NSString::from_str(address.server.host.as_str())));
    parts.setPort(address.server.port.map(NSNumber::new_u16).as_deref());
    // The components write what a URL cannot hold (spaces, umlauts) in its percent form.
    parts.setPath(Some(&NSString::from_str(&address.path.to_string())));
    parts.URL().ok_or_else(|| io::ErrorKind::InvalidInput.into())
}

/// What the system calls `scheme`; `None` for those filemar connects itself.
fn url_scheme(scheme: Scheme) -> Option<&'static str> {
    match scheme {
        Scheme::Smb => Some("smb"),
        Scheme::Dav => Some("http"),
        Scheme::Davs => Some("https"),
        Scheme::Sftp | Scheme::Ftp | Scheme::Ftps => None,
    }
}

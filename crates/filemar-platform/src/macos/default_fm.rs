//! "Use filemar as default file manager (OS-wide)": filemar as the application macOS opens volumes with, and as the
//! file viewer other programs show an item in ("Show in Finder"). Ordinary folders stay with the Finder: Launch
//! Services refuses every change of the default for them, even one that names the Finder.

use super::{file_url, installation};
use crate::PlatformError;
use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::NSWorkspace;
use objc2_core_foundation::{
    CFPreferencesCopyValue, CFPreferencesSetValue, CFPreferencesSynchronize, CFString, kCFPreferencesAnyApplication,
    kCFPreferencesAnyHost, kCFPreferencesCurrentUser,
};
use objc2_foundation::{NSBundle, NSError, NSString, NSURL};
use objc2_uniform_type_identifiers::UTTypeVolume;
use std::io;
use std::sync::mpsc;

/// The user's preference, shared by all programs, that names the file viewer by its bundle identifier. Not set, it is
/// the Finder.
const FILE_VIEWER: &str = "NSFileViewer";
const FINDER: &str = "com.apple.finder";

/// Whether volumes open in filemar and other programs show items in it.
pub(super) fn is_default() -> bool {
    autoreleasepool(|_| own_id().is_some_and(|id| opens_volumes(&id) && is_file_viewer(&id)))
}

/// Makes filemar the default, or gives volumes and the file viewer back to the Finder. macOS asks the user whether to
/// change the application for volumes, and their answer holds for the file viewer as well.
///
/// Blocking until the user has answered: call it from a worker.
pub(super) fn set(on: bool) -> io::Result<()> {
    autoreleasepool(|_| {
        // Launch Services knows applications only, and not by the temporary copy macOS may run a downloaded one from.
        installation::installation().map_err(|_| PlatformError::OutsideApp)?;
        let id = own_id().ok_or(PlatformError::OutsideApp)?;
        let app = if on { NSBundle::mainBundle().bundleURL() } else { finder()? };
        open_volumes_with(&app)?;
        if opens_volumes(&id) != on {
            return Ok(());
        }
        match on {
            true => set_file_viewer(Some(&id)),
            // Another program the user has chosen since stays.
            false if is_file_viewer(&id) => set_file_viewer(None),
            false => Ok(()),
        }
    })
}

/// The bundle identifier of the running `filemar.app`; `None` outside of one.
fn own_id() -> Option<String> {
    Some(NSBundle::mainBundle().bundleIdentifier()?.to_string())
}

fn finder() -> io::Result<Retained<NSURL>> {
    NSWorkspace::sharedWorkspace()
        .URLForApplicationWithBundleIdentifier(&NSString::from_str(FINDER))
        .ok_or_else(|| io::ErrorKind::NotFound.into())
}

/// Compared by identifier: which of several copies macOS starts is its own choice.
fn opens_volumes(id: &str) -> bool {
    // SAFETY: a constant of the framework.
    let app = NSWorkspace::sharedWorkspace().URLForApplicationToOpenContentType(unsafe { UTTypeVolume });
    app.and_then(|app| NSBundle::bundleWithURL(&app)?.bundleIdentifier()).is_some_and(|found| found.to_string() == id)
}

fn open_volumes_with(app: &NSURL) -> io::Result<()> {
    let (answer, answered) = mpsc::channel();
    let done = block2::RcBlock::new(move |error: *mut NSError| {
        // SAFETY: nil or an error that lives as long as the call.
        let result = unsafe { error.as_ref() }.map_or(Ok(()), |error| Err(file_url::failure(error)));
        let _ = answer.send(result);
    });
    // SAFETY: a constant of the framework.
    let volume = unsafe { UTTypeVolume };
    NSWorkspace::sharedWorkspace().setDefaultApplicationAtURL_toOpenContentType_completionHandler(
        app,
        volume,
        Some(&done),
    );
    // The system holds a copy of its own: without this one the channel ends when it drops it unanswered.
    drop(done);
    answered.recv().unwrap_or_else(|_| Err(io::ErrorKind::Interrupted.into()))
}

fn is_file_viewer(id: &str) -> bool {
    // SAFETY: constants of the framework.
    let (all, user, host) = unsafe { (kCFPreferencesAnyApplication, kCFPreferencesCurrentUser, kCFPreferencesAnyHost) };
    CFPreferencesCopyValue(&CFString::from_str(FILE_VIEWER), all, user, host)
        .and_then(|value| value.downcast::<CFString>().ok())
        .is_some_and(|viewer| viewer.to_string() == id)
}

/// Names the file viewer, or with `None` leaves it to the system. Programs read it when they start.
fn set_file_viewer(id: Option<&str>) -> io::Result<()> {
    let id = id.map(CFString::from_str);
    // SAFETY: constants of the framework, and the value is a string as the preference holds one.
    let written = unsafe {
        let (all, user, host) = (kCFPreferencesAnyApplication, kCFPreferencesCurrentUser, kCFPreferencesAnyHost);
        CFPreferencesSetValue(&CFString::from_str(FILE_VIEWER), id.as_deref().map(|id| id.as_ref()), all, user, host);
        CFPreferencesSynchronize(all, user, host)
    };
    if written { Ok(()) } else { Err(io::ErrorKind::PermissionDenied.into()) }
}

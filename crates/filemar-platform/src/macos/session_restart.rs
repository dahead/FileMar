//! filemar comes back after a system restart: macOS itself opens the programs that ran at logout again ("Reopen
//! windows when logging back in"), without telling them so. What filemar adds is a note in its user defaults that the
//! login session ended it, so the next start brings the windows back whatever the settings say.

use crate::types::ProcessEnd;
use filemar_core::store::ConfigDir;
use objc2::msg_send;
use objc2::rc::{Retained, autoreleasepool};
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventManager, NSString, NSUserDefaults};

/// The note's key in the user defaults.
const ENDED_WITH_SESSION: &str = "EndedWithSession";

/// `kAEQuitReason`: the attribute of a quit event that says why the program has to quit.
const QUIT_REASON: u32 = u32::from_be_bytes(*b"why?");

/// The reasons that end the login session: `kAELogOut`, `kAEReallyLogOut`, `kAEShowRestartDialog`,
/// `kAEShowShutdownDialog`, `kAERestart` and `kAEShutDown`.
const SESSION_ENDS: [u32; 6] = [
    u32::from_be_bytes(*b"logo"),
    u32::from_be_bytes(*b"rlgo"),
    u32::from_be_bytes(*b"rrst"),
    u32::from_be_bytes(*b"rsdn"),
    u32::from_be_bytes(*b"rest"),
    u32::from_be_bytes(*b"shut"),
];

/// Whether the last filemar ended with its login session.
pub(super) fn is_left() -> bool {
    !ConfigDir::is_overridden()
        && autoreleasepool(|_| {
            NSUserDefaults::standardUserDefaults().boolForKey(&NSString::from_str(ENDED_WITH_SESSION))
        })
}

/// filemar runs: the note of the last end is used up.
pub(super) fn register() {
    note(false);
}

/// The process ends: notes whether the login session ends with it.
pub(super) fn settle(end: ProcessEnd) {
    note(match end {
        ProcessEnd::Quit => false,
        // The Dock's "Quit" comes from outside as well: only the event's reason tells them apart.
        ProcessEnd::FromOutside => session_ends(),
    });
}

fn note(ended_with_session: bool) {
    // A process with a config folder of its own shares the user defaults with the usual one.
    if ConfigDir::is_overridden() {
        return;
    }
    autoreleasepool(|_| {
        let defaults = NSUserDefaults::standardUserDefaults();
        let key = NSString::from_str(ENDED_WITH_SESSION);
        if ended_with_session {
            defaults.setBool_forKey(true, &key);
        } else {
            defaults.removeObjectForKey(&key);
        }
        // The process may be gone before the defaults are written on their own.
        defaults.synchronize();
    });
}

/// Whether the Apple event being handled asks to quit because the login session ends.
fn session_ends() -> bool {
    autoreleasepool(|_| {
        let Some(event) = NSAppleEventManager::sharedAppleEventManager().currentAppleEvent() else { return false };
        // SAFETY: the method takes a four-character code (`AEKeyword`, a `u32`) and returns a descriptor or nil.
        let reason: Option<Retained<NSAppleEventDescriptor>> =
            unsafe { msg_send![&event, attributeDescriptorForKeyword: QUIT_REASON] };
        // Either accessor gives 0 when the code is of the other kind.
        reason.is_some_and(|r| SESSION_ENDS.contains(&r.enumCodeValue()) || SESSION_ENDS.contains(&r.typeCodeValue()))
    })
}

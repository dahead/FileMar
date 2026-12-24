//! Start at login: a launch agent of the user's, `~/Library/LaunchAgents/filemar.plist`. macOS lists it under Login
//! Items, where the user can also turn it off without this file changing.

use filemar_core::APP_NAME;
use filemar_core::launch::Switch;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSPropertyListFormat, NSPropertyListSerialization, NSString};
use std::io;
use std::path::{Path, PathBuf};

fn agent_path() -> Option<PathBuf> {
    Some(dirs::home_dir()?.join("Library/LaunchAgents").join(APP_NAME).with_extension("plist"))
}

pub(super) fn is_enabled() -> bool {
    agent_path().is_some_and(|file| file.is_file())
}

/// Starts `exe` at login, or no longer with `None`.
pub(super) fn set(exe: Option<&Path>) -> io::Result<()> {
    let file = agent_path().ok_or(io::ErrorKind::NotFound)?;
    let Some(exe) = exe else {
        return match std::fs::remove_file(&file) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    };
    let agent = agent(exe)?;
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(&file, agent)
}

/// The launch agent that starts `exe`, as launchd reads it.
fn agent(exe: &Path) -> io::Result<Vec<u8>> {
    let exe = exe.to_str().ok_or(io::ErrorKind::InvalidInput)?;
    autoreleasepool(|_| {
        let text = |text: &str| NSString::from_str(text);
        let yes = || object(NSNumber::new_bool(true));
        let command = NSArray::from_retained_slice(&[text(exe), text(&Switch::Autostart.to_string())]);
        let entries: [(&str, Retained<AnyObject>); 5] = [
            ("Label", object(text(APP_NAME))),
            ("ProgramArguments", object(command)),
            ("RunAtLoad", yes()),
            // A program with windows: launchd does not slow it down like a service in the background.
            ("ProcessType", object(text("Interactive"))),
            // Programs started from filemar go on running when it quits.
            ("AbandonProcessGroup", yes()),
        ];
        let keys = entries.each_ref().map(|(key, _)| text(key));
        let keys: Vec<&NSString> = keys.iter().map(|key| &**key).collect();
        let values = entries.map(|(_, value)| value);
        let table = NSDictionary::from_retained_objects(&keys, &values);
        // SAFETY: strings, booleans and an array of strings are all a property list may hold.
        let data = unsafe {
            NSPropertyListSerialization::dataWithPropertyList_format_options_error(
                &table,
                NSPropertyListFormat::XMLFormat_v1_0,
                0,
            )
        };
        data.map(|data| data.to_vec()).map_err(|e| super::file_url::failure(&e))
    })
}

fn object<T: objc2::Message>(value: Retained<T>) -> Retained<AnyObject> {
    // SAFETY: every Objective-C object is an `AnyObject`.
    unsafe { Retained::cast_unchecked(value) }
}

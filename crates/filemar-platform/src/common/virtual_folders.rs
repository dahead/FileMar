//! Listing "This PC" (the virtual folder `::ThisPC`): the drives and mounted volumes as folder items named by their
//! absolute root path, so the list's `folder.join(name)` is the drive itself.

use crate::types::{Location, LocationGroup};
use filemar_fs::listing::{ATTR_DIRECTORY, ItemMeta};
use std::ffi::OsStr;

/// Visits the drive and network locations of `locations` as folders (each root once), and `label` with each one's
/// display name.
pub(crate) fn list_drives(
    locations: &[Location],
    visit: &mut dyn FnMut(&OsStr, ItemMeta),
    label: &mut dyn FnMut(&OsStr, &str),
) {
    let mut seen: Vec<&std::path::Path> = Vec::new();
    for loc in locations.iter().filter(|l| matches!(l.group, LocationGroup::Drives | LocationGroup::Network)) {
        if seen.contains(&loc.path.as_path()) {
            continue;
        }
        seen.push(&loc.path);
        visit(loc.path.as_os_str(), ItemMeta { attrs: ATTR_DIRECTORY, ..Default::default() });
        label(loc.path.as_os_str(), &drive_label(loc));
    }
}

/// Display name of a drive in This PC: its name, with its device where the system names one – "Data (/dev/sda1)"
/// on Linux; on Windows the name already holds the letter ("System (C:)").
pub(crate) fn drive_label(loc: &Location) -> String {
    match &loc.device {
        Some(device) => format!("{} ({device})", loc.name),
        None => loc.name.clone(),
    }
}

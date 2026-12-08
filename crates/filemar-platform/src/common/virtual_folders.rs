//! Listing "This PC" (`Places::this_pc`): the drives and mounted volumes with their display names.

use crate::types::{Location, LocationGroup, ThisPcDrive};

/// The drive and network locations of `locations`, each root once, with their display names.
pub(crate) fn list_drives(locations: &[Location]) -> Vec<ThisPcDrive> {
    let mut drives: Vec<ThisPcDrive> = Vec::new();
    for loc in locations.iter().filter(|l| matches!(l.group, LocationGroup::Drives | LocationGroup::Network)) {
        if drives.iter().any(|d| d.root == loc.path) {
            continue;
        }
        drives.push(ThisPcDrive { root: loc.path.clone(), label: drive_label(loc) });
    }
    drives
}

/// Display name of a drive in This PC: its name, with its device where the system names one – "Data (/dev/sda1)"
/// on Linux; on Windows the name already holds the letter ("System (C:)").
pub(crate) fn drive_label(loc: &Location) -> String {
    match &loc.device {
        Some(device) => format!("{} ({device})", loc.label()),
        None => loc.label().into_owned(),
    }
}

//! Listing "This PC" (see `filemar_core::virtual_folder`): the drives and mounted volumes as folder items named by
//! their absolute root path, so the list's `folder.join(name)` is the drive itself.

use crate::{Location, LocationGroup};
use filemar_core::listing::{ATTR_DIRECTORY, ItemMeta};
use std::ffi::OsStr;

/// Visits the drive and network locations of `locations` as folders (each root once), and `label` with each one's
/// display name.
pub fn list_drives(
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
pub fn drive_label(loc: &Location) -> String {
    match &loc.device {
        Some(device) => format!("{} ({device})", loc.name),
        None => loc.name.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LocationKind;

    #[test]
    fn drives_are_listed_once_by_their_root() {
        let drive = Location::new("Data", "/mnt/data", LocationGroup::Drives, LocationKind::FixedDrive);
        let home = Location::new("Home", "/home/me", LocationGroup::User, LocationKind::Home);
        let mut names = Vec::new();
        list_drives(&[drive.clone(), home, drive], &mut |name, _| names.push(name.to_owned()), &mut |_, _| {});
        assert_eq!(names, ["/mnt/data"]);
    }

    #[test]
    fn a_drive_label_shows_the_device() {
        let mut drive = Location::new("Data", "/mnt/data", LocationGroup::Drives, LocationKind::FixedDrive);
        drive.device = Some("/dev/sda1".into());
        assert_eq!(drive_label(&drive), "Data (/dev/sda1)");
    }

    #[test]
    fn a_drive_without_device_keeps_its_name() {
        let drive = Location::new("System (C:)", r"C:\", LocationGroup::Drives, LocationKind::FixedDrive);
        assert_eq!(drive_label(&drive), "System (C:)");
    }
}

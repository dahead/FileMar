//! Listing "This PC" (see `filemar_core::virtual_folder`): the drives and mounted volumes as folder items named by
//! their absolute root path, so the list's `folder.join(name)` is the drive itself.

use crate::{Location, LocationGroup};
use filemar_core::listing::{ATTR_DIRECTORY, ItemMeta};
use std::ffi::OsStr;

/// Visits the drive and network locations of `locations` as folders (each root once).
pub fn list_drives(locations: &[Location], visit: &mut dyn FnMut(&OsStr, ItemMeta)) {
    let mut seen: Vec<&std::path::Path> = Vec::new();
    for loc in locations.iter().filter(|l| matches!(l.group, LocationGroup::Drives | LocationGroup::Network)) {
        if seen.contains(&loc.path.as_path()) {
            continue;
        }
        seen.push(&loc.path);
        visit(loc.path.as_os_str(), ItemMeta { attrs: ATTR_DIRECTORY, ..Default::default() });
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
        list_drives(&[drive.clone(), home, drive], &mut |name, _| names.push(name.to_owned()));
        assert_eq!(names, ["/mnt/data"]);
    }
}

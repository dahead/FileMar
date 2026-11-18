//! Which paths are places with their own icon (drives, user folders, cloud roots, network drives, This PC, the
//! trash), for the views that only know a path: the file list (This PC, the home folder holding Documents), tabs and
//! the address bar. Built from the locations and the network monitor's drives, kept in [`crate::shared::Shared`] and
//! built again only when they change; lookups compare paths component by component without allocating.

use crate::network::NetSnapshot;
use filemar_core::paths::PathCase;
use filemar_core::virtual_folder;
use filemar_platform::{Location, LocationGroup, PlaceIcon};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

#[derive(Default, PartialEq)]
pub struct Places {
    entries: Vec<(PathBuf, PlaceIcon)>,
    case: PathCase,
}

impl Places {
    /// The places of the locations read at start (user folders, cloud roots) and the drives and network locations
    /// (the monitor's once it has looked, which follow plugged-in drives and new mappings).
    pub fn build(locations: &[Location], net: &NetSnapshot, case: PathCase) -> Self {
        let mut entries: Vec<(PathBuf, PlaceIcon)> = Vec::new();
        let mut add = |l: &Location| {
            let Some(place) = PlaceIcon::of(l.kind) else { return };
            let place = match (place, net.states.get(&l.path)) {
                // A remembered drive the monitor found connected shows as connected (like the navigation pane).
                (PlaceIcon::NetworkDriveOff, Some(s)) if s.connected => PlaceIcon::NetworkDrive,
                (place, _) => place,
            };
            if !entries.iter().any(|(p, _)| same_path(case, p, &l.path)) {
                entries.push((l.path.clone(), place));
            }
        };
        let drives = |l: &&Location| matches!(l.group, LocationGroup::Drives | LocationGroup::Network);
        // The monitor's cloud folders once it has looked (sync clients set up later included).
        let cloud = |l: &&Location| l.group == LocationGroup::Cloud;
        if net.ready {
            net.drives.iter().chain(&net.locations).chain(&net.cloud).for_each(&mut add);
        } else {
            locations.iter().filter(|l| drives(l) || cloud(l)).for_each(&mut add);
        }
        locations.iter().filter(|l| !drives(l) && !cloud(l)).for_each(&mut add);
        Places { entries, case }
    }

    /// The place at `path`, if it is one.
    pub fn of(&self, path: &Path) -> Option<PlaceIcon> {
        if virtual_folder::is_this_pc(path) {
            return Some(PlaceIcon::ThisPc);
        }
        if virtual_folder::is_trash(path) {
            return Some(PlaceIcon::Trash);
        }
        self.entries.iter().find(|(p, _)| same_path(self.case, p, path)).map(|(_, place)| *place)
    }

    /// The places shown as items of `folder`, by item name: This PC lists the drives by their root path, any other
    /// folder its subfolders that are places (the home folder's Documents, …). Usually empty.
    pub fn children(&self, folder: &Path) -> Vec<(&OsStr, PlaceIcon)> {
        if virtual_folder::is_this_pc(folder) {
            let drive = |p: &PlaceIcon| !p.is_folder();
            return self.entries.iter().filter(|(_, p)| drive(p)).map(|(path, p)| (path.as_os_str(), *p)).collect();
        }
        self.entries
            .iter()
            .filter(|(path, _)| path.parent().is_some_and(|parent| same_path(self.case, parent, folder)))
            .filter_map(|(path, p)| Some((path.file_name()?, *p)))
            .collect()
    }
}

/// Whether `a` and `b` name the same path under `case` (trailing separators do not count), without allocating.
fn same_path(case: PathCase, a: &Path, b: &Path) -> bool {
    let (mut a, mut b) = (a.components(), b.components());
    loop {
        match (a.next(), b.next()) {
            (None, None) => return true,
            (Some(x), Some(y)) if case.os_eq(x.as_os_str(), y.as_os_str()) => {}
            _ => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use filemar_platform::LocationKind;

    fn places(case: PathCase) -> Places {
        let locations = [
            Location::new("Home", "/home/me", LocationGroup::User, LocationKind::Home),
            Location::new("Documents", "/home/me/Documents", LocationGroup::User, LocationKind::Documents),
            Location::new("Work", "/home/me/work", LocationGroup::Bookmarks, LocationKind::Folder),
            Location::new("Data", "/mnt/data/", LocationGroup::Drives, LocationKind::FixedDrive),
        ];
        Places::build(&locations, &NetSnapshot::default(), case)
    }

    #[test]
    fn places_are_found_by_path() {
        let p = places(PathCase::Sensitive);
        assert_eq!(p.of(Path::new("/home/me/")), Some(PlaceIcon::Home));
        assert_eq!(p.of(Path::new("/mnt/data")), Some(PlaceIcon::FixedDrive));
        assert_eq!(p.of(Path::new("/home/me/work")), None, "a bookmark keeps the folder icon");
        assert_eq!(p.of(Path::new("/home/Me")), None);
        assert_eq!(places(PathCase::Insensitive).of(Path::new("/HOME/ME")), Some(PlaceIcon::Home));
        assert_eq!(p.of(Path::new(virtual_folder::THIS_PC)), Some(PlaceIcon::ThisPc));
        assert_eq!(p.of(Path::new(virtual_folder::TRASH)), Some(PlaceIcon::Trash));
    }

    #[test]
    fn children_are_the_places_inside_a_folder() {
        let p = places(PathCase::Sensitive);
        assert_eq!(p.children(Path::new("/home/me")), [(OsStr::new("Documents"), PlaceIcon::Documents)]);
        assert!(p.children(Path::new("/home/me/Documents")).is_empty());
        let this_pc = p.children(Path::new(virtual_folder::THIS_PC));
        assert_eq!(this_pc, [(OsStr::new("/mnt/data/"), PlaceIcon::FixedDrive)]);
    }
}

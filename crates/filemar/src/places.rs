//! Which paths are places with their own icon (drives, user folders, cloud roots, network drives, This PC, the
//! trash), for the views that only know a path: the file list (This PC, the home folder holding Documents), tabs and
//! the address bar. Built from the locations and the network monitor's drives, kept in
//! [`crate::app_state::discovery::Discovery`] and built again only when they change; lookups compare paths component
//! by component without allocating.

use crate::network::NetSnapshot;
use filemar_fs::path::PathCase;
use filemar_fs::path::PlaceKind;
use filemar_platform::{Location, LocationGroup, PlaceIcon};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

#[derive(Default, PartialEq)]
pub(crate) struct Places {
    entries: Vec<(PathBuf, PlaceIcon)>,
    case: PathCase,
}

impl Places {
    /// The places of the locations read at start (user folders, cloud roots) and the drives and network locations
    /// (the monitor's once it has looked, which follow plugged-in drives and new mappings).
    pub(crate) fn build(locations: &[Location], net: &NetSnapshot, case: PathCase) -> Self {
        let mut entries: Vec<(PathBuf, PlaceIcon)> = Vec::new();
        let mut add = |l: &Location| {
            let Some(place) = PlaceIcon::of(l.kind) else { return };
            let place = match (place, net.states.get(l.path.as_path())) {
                // A remembered drive the monitor found connected shows as connected (like the navigation pane).
                (PlaceIcon::NetworkDriveOff, Some(s)) if s.connected => PlaceIcon::NetworkDrive,
                (place, _) => place,
            };
            if !entries.iter().any(|(p, _)| same_path(case, p, &l.path)) {
                entries.push((l.path.to_path_buf(), place));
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
    pub(crate) fn of(&self, path: &Path) -> Option<PlaceIcon> {
        match PlaceKind::of(path, &filemar_platform::place_rules()) {
            PlaceKind::ThisPc => return Some(PlaceIcon::ThisPc),
            PlaceKind::Trash => return Some(PlaceIcon::Trash),
            _ => {}
        }
        self.entries.iter().find(|(p, _)| same_path(self.case, p, path)).map(|(_, place)| *place)
    }

    /// The places shown as items of `folder`, by item name: This PC lists the drives by their root path, any other
    /// folder its subfolders that are places (the home folder's Documents, …). Usually empty.
    pub(crate) fn children(&self, folder: &Path) -> Vec<(&OsStr, PlaceIcon)> {
        if PlaceKind::of(folder, &filemar_platform::place_rules()).is_this_pc() {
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

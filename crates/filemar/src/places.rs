//! Which places have their own icon (drives, user folders, cloud roots, network drives, This PC, the trash), for
//! the file list (This PC's drives, the home folder holding Documents), the navigation pane, tabs and the address
//! bar. Built from the locations and the network monitor's drives, kept in
//! [`crate::app_state::discovery::Discovery`] and built again only when they change.

use crate::network::NetSnapshot;
use filemar_fs::path::{LocalPath, PathCase, Place};
use filemar_platform::{Location, LocationGroup, PlaceIcon};
use std::ffi::OsStr;
use std::sync::Arc;

/// The places as they are now, shared by every window, with a version that changes only when they do (lists
/// compare it to mark their items again).
#[derive(Clone, Default)]
pub(crate) struct SharedPlaces {
    pub(crate) places: Arc<Places>,
    pub(crate) version: PlacesVersion,
}

/// Counted up whenever the shared places change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PlacesVersion(u64);

impl PlacesVersion {
    pub(crate) fn next(self) -> PlacesVersion {
        PlacesVersion(self.0 + 1)
    }
}

#[derive(Default, PartialEq)]
pub(crate) struct Places {
    entries: Vec<PlaceEntry>,
    case: PathCase,
}

/// A folder that is a place with its own icon.
#[derive(PartialEq)]
struct PlaceEntry {
    path: LocalPath,
    icon: PlaceIcon,
}

impl Places {
    /// The places of the locations read at start (user folders, cloud roots) and the drives and network locations
    /// (the monitor's once it has looked, which follow plugged-in drives and new mappings).
    pub(crate) fn build(locations: &[Location], net: &NetSnapshot, case: PathCase) -> Self {
        let mut entries: Vec<PlaceEntry> = Vec::new();
        let mut add = |l: &Location| {
            let Some(icon) = PlaceIcon::of(l.kind) else { return };
            let icon = match (icon, net.states.get(&l.path)) {
                // A remembered drive the monitor found connected shows as connected (like the navigation pane).
                (PlaceIcon::NetworkDriveOff, Some(s)) if s.connected() => PlaceIcon::NetworkDrive,
                (icon, _) => icon,
            };
            if !entries.iter().any(|e| e.path.same(&l.path, case)) {
                entries.push(PlaceEntry { path: l.path.clone(), icon });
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

    /// The icon of `place`, if it is a place with one: This PC, the trash, a folder that is a drive, user folder,
    /// cloud root or network location.
    pub(crate) fn of(&self, place: &Place) -> Option<PlaceIcon> {
        match place {
            Place::ThisPc => Some(PlaceIcon::ThisPc),
            Place::Trash => Some(PlaceIcon::Trash),
            Place::Folder(path) => self.folder(path),
            Place::Archive(_)
            | Place::Remote(_)
            | Place::Jobs
            | Place::Shares(_)
            | Place::Tag(_)
            | Place::SavedSearch(_)
            | Place::Compare(_) => None,
        }
    }

    /// The icon of the folder `path`, if it is a place with one.
    pub(crate) fn folder(&self, path: &LocalPath) -> Option<PlaceIcon> {
        self.entries.iter().find(|e| e.path.same(path, self.case)).map(|e| e.icon)
    }

    /// The drive at `root` (an item of This PC), if it is one; a folder-shaped place is no drive.
    pub(crate) fn drive(&self, root: &LocalPath) -> Option<PlaceIcon> {
        self.folder(root).filter(|icon| !icon.is_folder())
    }

    /// The subfolders of `folder` that are places, by name (the home folder's Documents, …). Usually empty.
    pub(crate) fn subfolders(&self, folder: &LocalPath) -> Vec<(&OsStr, PlaceIcon)> {
        let inside = |e: &&PlaceEntry| e.path.parent().is_some_and(|parent| self.case.same_path(parent, folder));
        self.entries.iter().filter(inside).filter_map(|e| Some((e.path.file_name()?, e.icon))).collect()
    }
}

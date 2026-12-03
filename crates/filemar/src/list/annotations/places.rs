//! What the list knows about its items from the place it shows and the network: the drives' labels in This PC, the
//! network drives and mounts that do not answer, and whether the folder lies in a cloud folder with sync attributes
//! (the Status column).

use super::unreachable::Unreachable;
use crate::network::{NetHandle, NetSnapshot};
use filemar_fs::listing::ItemIx;
use filemar_platform::Location;
use filemar_view::core::ListCore;
use std::path::Path;
use std::sync::{Arc, OnceLock};

/// The place's facts about the shown items; each answers for the place, the items or the network check it was
/// taken from.
pub(in crate::list) struct PlaceItems {
    /// Display names by item name in This PC ("Data (/dev/sda1)" for `/mnt/data`), from its last read.
    labels: Vec<(String, String)>,
    /// The unreachable items of This PC.
    unreachable: Unreachable,
    /// The locations read at start, until the network monitor has looked.
    locations: Arc<OnceLock<Vec<Location>>>,
    /// The network monitor's last check.
    net: NetHandle,
    /// Whether the folder shows the Status column, and the cloud folders it was decided with.
    cloud: Option<(bool, CloudSeen)>,
}

/// Which cloud folders a decision was made with.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CloudSeen {
    /// The ones read at start, before the network monitor looked.
    AtStart,
    /// The network monitor's, as of this version of them.
    Checked(u64),
}

impl PlaceItems {
    pub(in crate::list) fn new(locations: Arc<OnceLock<Vec<Location>>>, net: NetHandle) -> Self {
        PlaceItems { labels: Vec::new(), unreachable: Unreachable::default(), locations, net, cloud: None }
    }

    /// This PC's read named its drives.
    pub(in crate::list) fn set_labels(&mut self, labels: Vec<(String, String)>) {
        self.labels = labels;
    }

    /// The name shown for `item`: a drive's label in This PC, else its name.
    pub(in crate::list) fn display_name<'b>(&'b self, core: &'b ListCore, item: ItemIx) -> &'b str {
        let name = core.listing().name(item);
        if self.labels.is_empty() || !core.place().kind().is_this_pc() {
            return name;
        }
        self.labels.iter().find(|(n, _)| n == name).map_or(name, |(_, label)| label)
    }

    /// Follows the network monitor's last check `snapshot` (only in This PC; work only when the check or the items
    /// changed).
    pub(in crate::list) fn sync_unreachable(&mut self, core: &ListCore, snapshot: &NetSnapshot) {
        self.unreachable.sync(core, snapshot);
    }

    pub(in crate::list) fn is_unreachable(&self, item: ItemIx) -> bool {
        self.unreachable.contains(item)
    }

    /// Decides again whether `folder` lies in a cloud folder with sync attributes, when the network monitor's cloud
    /// folders changed since (work only then).
    pub(in crate::list) fn sync_cloud(&mut self, folder: &Path) {
        // The monitor's cloud folders once it has looked (sync clients set up later included), else the ones read
        // at start.
        let net = self.net.snapshot();
        let seen = if net.ready { CloudSeen::Checked(net.cloud_version) } else { CloudSeen::AtStart };
        if self.cloud.is_some_and(|(_, s)| s == seen) {
            return;
        }
        let Some(locations) = (if net.ready { Some(&net.cloud) } else { self.locations.get() }) else { return };
        let case = filemar_platform::current().path_case();
        let cloud = locations.iter().any(|l| l.sync_state && case.is_under(folder, &l.path));
        self.cloud = Some((cloud, seen));
    }

    /// Whether the folder lies in a cloud folder with sync attributes (Cloud Files API): the status column is shown
    /// there (not in a Nextcloud folder on Linux, whose files carry no sync state).
    pub(in crate::list) fn is_cloud(&self) -> bool {
        self.cloud.is_some_and(|(cloud, _)| cloud)
    }

    /// The list goes to another folder: whether it is in a cloud folder is decided again.
    pub(in crate::list) fn leave(&mut self) {
        self.cloud = None;
    }
}

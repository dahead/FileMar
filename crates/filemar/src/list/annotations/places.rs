//! What the list knows about its items from the place it shows and the network: the network drives and mounts of
//! This PC that do not answer, and whether the folder lies in a cloud folder whose files tell their sync state (the Status
//! column).

use super::item_source::ItemSource;
use super::unreachable::Unreachable;
use crate::network::{NetHandle, NetSnapshot};
use filemar_fs::listing::ItemIx;
use filemar_fs::path::LocalPath;
use filemar_platform::Location;
use filemar_view::core::ListCore;
use std::sync::{Arc, OnceLock};

/// The place's facts about the shown items; each answers for the place, the items or the network check it was
/// taken from.
pub(in crate::list) struct PlaceItems {
    /// The unreachable items of This PC.
    unreachable: Unreachable,
    /// The locations read at start, until the network monitor has looked.
    locations: Arc<OnceLock<Vec<Location>>>,
    /// The network monitor's last check.
    net: NetHandle,
    /// Whether the folder lies in a cloud folder (`None`: not decided for this folder yet).
    cloud: Option<CloudDecision>,
}

/// Whether the folder shows the Status column, and the cloud folders that was decided with.
#[derive(Clone, Copy)]
struct CloudDecision {
    in_cloud: bool,
    seen: CloudSeen,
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
        PlaceItems { unreachable: Unreachable::default(), locations, net, cloud: None }
    }

    /// Follows the network monitor's last check `snapshot` (only for This PC's drives; work only when the check or
    /// the items changed).
    pub(in crate::list) fn sync_unreachable(&mut self, core: &ListCore, source: &ItemSource, snapshot: &NetSnapshot) {
        self.unreachable.sync(core, source, snapshot);
    }

    pub(in crate::list) fn is_unreachable(&self, item: ItemIx) -> bool {
        self.unreachable.contains(item)
    }

    /// Decides again whether `folder` lies in a cloud folder whose files tell their sync state (none: no folder on this computer),
    /// when the network monitor's cloud folders changed since (work only then).
    pub(in crate::list) fn sync_cloud(&mut self, folder: Option<&LocalPath>) {
        // The monitor's cloud folders once it has looked (sync clients set up later included), else the ones read
        // at start.
        let net = self.net.snapshot();
        let seen = if net.ready { CloudSeen::Checked(net.cloud_version) } else { CloudSeen::AtStart };
        if self.cloud.is_some_and(|d| d.seen == seen) {
            return;
        }
        let Some(locations) = (if net.ready { Some(&net.cloud) } else { self.locations.get() }) else { return };
        let case = filemar_platform::current().path_case();
        let in_cloud = folder.is_some_and(|f| locations.iter().any(|l| l.sync_state && case.is_under(f, &l.path)));
        self.cloud = Some(CloudDecision { in_cloud, seen });
    }

    /// Whether the folder lies in a cloud folder whose files tell their sync state: the Status column is shown there
    /// (not in one whose files are all on the disk, such as a Nextcloud folder without virtual files).
    pub(in crate::list) fn is_cloud(&self) -> bool {
        self.cloud.is_some_and(|d| d.in_cloud)
    }

    /// The list goes to another folder: whether it is in a cloud folder is decided again.
    pub(in crate::list) fn leave(&mut self) {
        self.cloud = None;
    }
}

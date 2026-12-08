//! Network drives and mounts in This PC that do not answer: grayed out with a red cross on the icon, like the
//! navigation pane shows them (the network monitor checks them, `crate::network`).

use super::item_source::ItemSource;
use crate::network::NetSnapshot;
use filemar_fs::listing::ItemIx;
use filemar_view::core::{IndexStamp, ListCore};

/// The unreachable items of This PC, by item index.
#[derive(Default)]
pub(super) struct Unreachable {
    key: UnreachableKey,
    items: Vec<ItemIx>,
}

/// What the unreachable items were looked up for.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct UnreachableKey {
    /// The network monitor's check.
    network: u64,
    /// What an item index means.
    stamp: IndexStamp,
    /// How many items the folder has.
    items: usize,
}

impl Unreachable {
    pub(super) fn contains(&self, item: ItemIx) -> bool {
        !self.items.is_empty() && self.items.contains(&item)
    }

    /// Follows the network monitor's last check (only for This PC's drives; work only when the check or the items
    /// changed).
    pub(super) fn sync(&mut self, core: &ListCore, source: &ItemSource, snapshot: &NetSnapshot) {
        let ItemSource::Drives(drives) = source else {
            self.items.clear();
            return;
        };
        let key = UnreachableKey {
            network: snapshot.version,
            stamp: core.content().index_stamp(),
            items: core.listing().len(),
        };
        if self.key == key {
            return;
        }
        self.key = key;
        self.items.clear();
        if snapshot.states.values().all(|s| s.reachable()) {
            return;
        }
        for i in core.listing().ixs() {
            if let Some(drive) = drives.get(i)
                && snapshot.states.get(&drive.root).is_some_and(|s| !s.reachable())
            {
                self.items.push(i);
            }
        }
    }
}

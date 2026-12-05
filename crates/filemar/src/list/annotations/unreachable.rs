//! Network drives and mounts in This PC that do not answer: grayed out with a red cross on the icon, like the
//! navigation pane shows them (the network monitor checks them, `crate::network`).

use super::item_source::ItemSource;
use crate::network::NetSnapshot;
use filemar_fs::listing::ItemIx;
use filemar_view::core::ListCore;

/// The unreachable items of This PC, by item index.
#[derive(Default)]
pub(super) struct Unreachable {
    /// (network snapshot version, load generation, index epoch, item count) the list was built for.
    key: (u64, u64, u64, usize),
    items: Vec<ItemIx>,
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
        let key = (
            snapshot.version,
            core.content().index_stamp().load,
            core.content().index_stamp().epoch,
            core.listing().len(),
        );
        if self.key == key {
            return;
        }
        self.key = key;
        self.items.clear();
        if snapshot.states.values().all(|s| s.reachable) {
            return;
        }
        for i in core.listing().ixs() {
            if let Some(drive) = drives.get(i)
                && snapshot.states.get(drive.root.as_path()).is_some_and(|s| !s.reachable)
            {
                self.items.push(i);
            }
        }
    }
}

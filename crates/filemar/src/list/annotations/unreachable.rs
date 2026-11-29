//! Network drives and mounts in This PC that do not answer: grayed out with a red cross on the icon, like the
//! navigation pane shows them (the network monitor checks them, `crate::network`).

use crate::list::core::ListCore;
use crate::list::geom::{Rect, V2, v2};
use crate::list::text::Painter;
use crate::network::NetSnapshot;
use filemar_fs::listing::ItemIx;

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

    /// Follows the network monitor's last check (only in This PC; work only when the check or the items changed).
    pub(super) fn sync(&mut self, core: &ListCore, snapshot: &NetSnapshot) {
        if !core.place().kind().is_this_pc() {
            self.items.clear();
            return;
        }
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
            // A drive's item is named by its whole root path, so the join is that path.
            let path = core.folder().join(core.listing().os_name(i));
            if snapshot.states.get(&path).is_some_and(|s| !s.reachable) {
                self.items.push(i);
            }
        }
    }
}

/// A small red cross at the lower right corner of the icon in `icon`.
pub(in crate::list) fn mark(painter: &mut Painter, icon: Rect) {
    let r = (icon.width() * 0.28).clamp(4.0, 10.0);
    let c = V2 { x: icon.max.x - r * 0.8, y: icon.max.y - r * 0.8 };
    painter.circle_filled(c, r, gpui::rgb(0xC42B1C));
    let d = r * 0.45;
    let white = gpui::white().into();
    painter.polyline(&[c - v2(d, d), c + v2(d, d)], 1.2, white);
    painter.polyline(&[c + v2(-d, d), c + v2(d, -d)], 1.2, white);
}

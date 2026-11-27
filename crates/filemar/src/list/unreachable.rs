//! Network drives and mounts in This PC that do not answer: grayed out with a red cross on the icon, like the
//! navigation pane shows them (the network monitor checks them, `crate::network`).

use super::FileList;
use super::geom::{Rect, V2, v2};
use super::text::Painter;
use crate::shared::Shared;
use gpui::Context;

/// The unreachable items of This PC, by item index.
#[derive(Default)]
pub(super) struct Unreachable {
    /// (network snapshot version, load generation, index epoch, item count) the list was built for.
    key: (u64, u64, u64, usize),
    items: Vec<u32>,
}

impl Unreachable {
    pub(super) fn contains(&self, item: u32) -> bool {
        !self.items.is_empty() && self.items.contains(&item)
    }
}

impl FileList {
    /// Follows the network monitor's last check (only in This PC; work only when the check or the items changed).
    pub(super) fn sync_unreachable(&mut self, cx: &Context<Self>) {
        if !filemar_core::virtual_folder::is_this_pc(&self.core.folder) {
            self.unreachable.items.clear();
            return;
        }
        let snapshot = Shared::get(cx).network.snapshot();
        let key = (snapshot.version, self.core.load_generation, self.core.index_epoch, self.core.listing.len());
        if self.unreachable.key == key {
            return;
        }
        self.unreachable.key = key;
        self.unreachable.items.clear();
        if snapshot.states.values().all(|s| s.reachable) {
            return;
        }
        for i in 0..self.core.listing.len() {
            // A drive's item is named by its whole root path, so the join is that path.
            let path = self.core.folder.join(self.core.listing.os_name(i));
            if snapshot.states.get(&path).is_some_and(|s| !s.reachable) {
                self.unreachable.items.push(i as u32);
            }
        }
    }

    pub(super) fn is_unreachable(&self, item: u32) -> bool {
        self.unreachable.contains(item)
    }
}

/// A small red cross at the lower right corner of the icon in `icon`.
pub(super) fn mark(painter: &mut Painter, icon: Rect) {
    let r = (icon.width() * 0.28).clamp(4.0, 10.0);
    let c = V2 { x: icon.max.x - r * 0.8, y: icon.max.y - r * 0.8 };
    painter.circle_filled(c, r, gpui::rgb(0xC42B1C));
    let d = r * 0.45;
    let white = gpui::white().into();
    painter.polyline(&[c - v2(d, d), c + v2(d, d)], 1.2, white);
    painter.polyline(&[c + v2(-d, d), c + v2(d, -d)], 1.2, white);
}

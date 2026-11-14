//! Drag & drop in the file list, list side: starting a drag of the selection ([`ListEvent::StartDrag`] – the window
//! hands it to the native drag & drop), the list as a drop target ([`FileList::drop_target`]: a folder item under
//! the pointer, otherwise the shown folder) with scrolling at the edges, and cut items shown faded.

use super::FileList;
use super::geom::V2;
pub use crate::ops::clip::CutMark;
use crate::theme::metrics as m;
use filemar_core::listing::FileItem;
use gpui::Context;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Instant;

/// The cut items of the shown folder, by item index.
#[derive(Default)]
pub(super) struct CutItems {
    /// (cut version, load generation, item count) the set was built for.
    key: (u64, u64, usize),
    pub(super) items: HashSet<u32>,
}

/// Distance from the list edge in which a drag scrolls the list.
const DRAG_SCROLL_EDGE: f32 = 28.0;

impl FileList {
    /// Follows the cut items of the clipboard (only work when the cut set, the folder or the items changed).
    pub(super) fn sync_cut(&mut self, cx: &Context<Self>) {
        let cut = cx.try_global::<CutMark>();
        let version = cut.map_or(0, |c| c.version);
        let key = (version, self.load_generation, self.listing.len());
        if self.cut.key == key {
            return;
        }
        self.cut.key = key;
        self.cut.items.clear();
        let Some(cut) = cut else { return };
        if cut.names.is_empty() {
            return;
        }
        if self.search.is_some() {
            self.cut_in_results(cut);
            return;
        }
        let case = self.platform.path_case();
        if case.path_key(&cut.folder) != case.path_key(&self.folder) {
            return;
        }
        for i in 0..self.listing.len() {
            if cut.names.contains(self.listing.name(i)) {
                self.cut.items.insert(i as u32);
            }
        }
    }

    /// Opacity of an item: hidden, cut and unreachable items (network drives in This PC) are faded.
    pub(super) fn fade(&self, item: u32, it: &FileItem) -> f32 {
        let cut = !self.cut.items.is_empty() && self.cut.items.contains(&item);
        if it.is_hidden() || cut || self.is_unreachable(item) { m::HIDDEN_OPACITY } else { 1.0 }
    }

    /// A file drag is over the window at `pos` (window coordinates): returns the folder a drop would go to – a
    /// folder item under the pointer (highlighted), otherwise the shown folder – or `None` when the list refuses
    /// (read-only folder, a dragged folder onto itself, pointer outside the list). Scrolls near the top and
    /// bottom edge. Call [`Self::drag_left`] when the drag leaves or ends.
    pub fn drop_target(
        &mut self,
        pos: gpui::Point<gpui::Pixels>,
        dragged: &[PathBuf],
        cx: &mut Context<Self>,
    ) -> Option<PathBuf> {
        let p = V2::from_point(pos);
        let before = self.drop_row;
        self.drop_row = None;
        let target = self.find_drop_target(p, dragged);
        if self.drop_row != before {
            cx.notify();
        }
        target
    }

    fn find_drop_target(&mut self, p: V2, dragged: &[PathBuf]) -> Option<PathBuf> {
        // A plugin's container takes its plugin's nodes (which ones is the drag's matter), nothing else.
        let nodes = dragged.first().is_some_and(|d| filemar_core::virtual_folder::vfs_level(d).is_some());
        let takes_nodes = nodes && self.in_vfs_level() && !self.is_container_searched();
        if !self.body.contains(p) || !(self.accepts_new_items() || takes_nodes) {
            return None;
        }
        self.drag_scroll(p);
        let content = p - self.origin;
        if let Some(row) = self.layout.hit(content, self.view.len()) {
            let item = self.view[row] as usize;
            if self.listing.item(item).is_dir() {
                let path = self.item_path(item);
                if dragged.contains(&path) {
                    return None;
                }
                self.drop_row = Some(row);
                return Some(path);
            }
        }
        Some(self.folder.clone())
    }

    /// The drag left the list or ended: no drop highlight.
    pub fn drag_left(&mut self, cx: &mut Context<Self>) {
        if self.drop_row.take().is_some() {
            cx.notify();
        }
    }

    fn drag_scroll(&mut self, p: V2) {
        let now = Instant::now();
        let dt = self.drag_tick.map_or(0.0, |t| now.duration_since(t).as_secs_f32()).min(0.05);
        self.drag_tick = Some(now);
        let clip = self.body;
        let speed = |depth: f32| (1.0 - depth / DRAG_SCROLL_EDGE).clamp(0.2, 1.0) * m::AUTOSCROLL_SPEED * dt;
        let mut delta = V2::ZERO;
        if p.y < clip.top() + DRAG_SCROLL_EDGE {
            delta.y = speed(p.y - clip.top());
        } else if p.y > clip.bottom() - DRAG_SCROLL_EDGE {
            delta.y = -speed(clip.bottom() - p.y);
        }
        if delta != V2::ZERO {
            let before = self.scroll.offset;
            self.scroll.by(delta);
            self.origin = self.origin - (self.scroll.offset - before);
        }
    }
}

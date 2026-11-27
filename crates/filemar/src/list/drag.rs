//! Drag & drop in the file list, list side: starting a drag of the selection ([`ListEvent::StartDrag`] – the window
//! hands it to the native drag & drop), the list as a drop target ([`FileList::drop_target`]: a folder item under
//! the pointer, otherwise the shown folder) with scrolling at the edges, and cut items shown faded.

use super::FileList;
use super::geom::V2;
use super::view::{DragOver, view_of};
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
    /// (cut version, load generation, index epoch, item count) the set was built for.
    key: (u64, u64, u64, usize),
    pub(super) items: HashSet<u32>,
}

/// Distance from the list edge in which a drag scrolls the list.
const DRAG_SCROLL_EDGE: f32 = 28.0;

impl FileList {
    /// Follows the cut items of the clipboard (only work when the cut set, the folder or the items changed).
    pub(super) fn sync_cut(&mut self, cx: &Context<Self>) {
        let cut = cx.try_global::<CutMark>();
        let version = cut.map_or(0, |c| c.version);
        let key = (version, self.core.load_generation, self.core.index_epoch, self.core.listing.len());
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
        let case = self.core.platform.path_case();
        if case.path_key(&cut.folder) != case.path_key(&self.core.folder) {
            return;
        }
        for i in 0..self.core.listing.len() {
            if cut.names.contains(self.core.listing.name(i)) {
                self.cut.items.insert(i as u32);
            }
        }
    }

    /// Opacity of an item: hidden, cut, unreachable (network drives in This PC) and (while comparing) unchanged
    /// items are faded.
    pub(super) fn fade(&self, item: u32, it: &FileItem) -> f32 {
        let same = self.compare_mark(item) == Some(filemar_core::compare::CompareMark::Same);
        let cut = !self.cut.items.is_empty() && self.cut.items.contains(&item);
        if same || it.is_hidden() || cut || self.is_unreachable(item) { m::HIDDEN_OPACITY } else { 1.0 }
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
        let row = self.core.drop_row.take();
        let view = view_of(self.core.mode());
        let over = match self.is_read_only() {
            true => DragOver { target: None, changed: view.drag_left(self) },
            false => view.drag_over(self, p, dragged),
        };
        if over.changed || self.core.drop_row != row {
            cx.notify();
        }
        over.target
    }

    /// The drop target in a grid of rows (`row_at` finds the row under a window point, after the edge scroll): a
    /// folder row under the pointer (marked as the drop row), else the shown folder; `None` outside the list and
    /// for a folder dropped onto itself.
    pub(super) fn grid_drop_target(
        &mut self,
        p: V2,
        dragged: &[PathBuf],
        row_at: fn(&Self, V2) -> Option<usize>,
    ) -> Option<PathBuf> {
        if !self.core.body.contains(p) {
            return None;
        }
        self.drag_scroll(p);
        if let Some(row) = row_at(self, p) {
            let item = self.core.view[row] as usize;
            if self.core.listing.item(item).is_dir() {
                let path = self.item_path(item);
                if dragged.contains(&path) {
                    return None;
                }
                self.core.drop_row = Some(row);
                return Some(path);
            }
        }
        Some(self.core.folder.clone())
    }

    /// The drag left the list or ended: no drop highlight.
    pub fn drag_left(&mut self, cx: &mut Context<Self>) {
        if self.core.drop_row.take().is_some() | view_of(self.core.mode()).drag_left(self) {
            cx.notify();
        }
    }

    pub(super) fn drag_scroll(&mut self, p: V2) {
        let now = Instant::now();
        let dt = self.core.drag_tick.map_or(0.0, |t| now.duration_since(t).as_secs_f32()).min(0.05);
        self.core.drag_tick = Some(now);
        let clip = self.core.body;
        let speed = |depth: f32| (1.0 - depth / DRAG_SCROLL_EDGE).clamp(0.2, 1.0) * m::AUTOSCROLL_SPEED * dt;
        let mut delta = V2::ZERO;
        if p.y < clip.top() + DRAG_SCROLL_EDGE {
            delta.y = speed(p.y - clip.top());
        } else if p.y > clip.bottom() - DRAG_SCROLL_EDGE {
            delta.y = -speed(clip.bottom() - p.y);
        }
        if delta != V2::ZERO {
            let before = self.core.scroll.offset;
            self.core.scroll.by(delta);
            self.core.origin = self.core.origin - (self.core.scroll.offset - before);
        }
    }
}

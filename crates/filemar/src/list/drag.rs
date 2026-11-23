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
        let key = (version, self.load_generation, self.index_epoch, self.listing.len());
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
        let before = (
            self.drop_row,
            self.scape_drop_block(),
            self.metro_drop_station(),
            self.space_drop_node(),
            self.library_drop_spot(),
        );
        self.drop_row = None;
        self.metro_forget_drop();
        self.space_forget_drop();
        self.library_forget_drop();
        let target = self.find_drop_target(p, dragged);
        if self.is_timeline() {
            self.timeline_note_drop(self.drop_row);
        }
        let after = (
            self.drop_row,
            self.scape_drop_block(),
            self.metro_drop_station(),
            self.space_drop_node(),
            self.library_drop_spot(),
        );
        if after != before {
            cx.notify();
        }
        target
    }

    fn find_drop_target(&mut self, p: V2, dragged: &[PathBuf]) -> Option<PathBuf> {
        if self.is_read_only() {
            return None;
        }
        // The metro map's stations take drops; its board's rows are the list's own.
        if self.is_metro() && !self.metro_board_holds(p) {
            return self.metro_drop_target(p, dragged);
        }
        if !self.body.contains(p) {
            return None;
        }
        if self.is_space() {
            return self.space_drop_target(p, dragged);
        }
        if self.is_library() {
            return self.library_drop_target(p, dragged);
        }
        // The whole room (the whole calendar) takes drops into its folder.
        if self.is_fps() || self.is_plat() || self.is_calendar() {
            return Some(self.folder.clone());
        }
        self.drag_scroll(p);
        let content = p - self.origin;
        // The landscape's layout is a stand-in grid: its platforms are found in the 3D scene.
        if self.is_landscape() {
            return self.scape_drop_target(p, dragged);
        }
        let row = if self.is_timeline() { self.timeline_row_at(p) } else { self.layout.hit(content, self.view.len()) };
        if let Some(row) = row {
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
        if self.drop_row.take().is_some()
            | self.scape_forget_drop()
            | self.metro_forget_drop()
            | self.space_forget_drop()
            | self.library_forget_drop()
        {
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

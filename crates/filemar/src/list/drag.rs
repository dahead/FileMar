//! Drag & drop in the file list, list side: starting a drag of the selection ([`ListEvent::StartDrag`] – the window
//! hands it to the native drag & drop), the list as a drop target ([`FileList::drop_target`]: a folder item under
//! the pointer, otherwise the shown folder) with scrolling at the edges, and cut items shown faded.

use super::FileList;
use super::geom::V2;
use super::view::DragOver;
pub(super) use crate::ops::clip::CutMark;
use filemar_fs::listing::FileItem;
use filemar_fs::listing::ItemIx;
use gpui::Context;
use std::collections::HashSet;
use std::path::PathBuf;

/// The cut items of the shown folder, by item index.
#[derive(Default)]
pub(super) struct CutItems {
    /// (cut version, load generation, index epoch, item count) the set was built for.
    key: (u64, u64, u64, usize),
    pub(super) items: HashSet<ItemIx>,
}

impl FileList {
    /// Follows the cut items of the clipboard (only work when the cut set, the folder or the items changed).
    pub(super) fn sync_cut(&mut self, cx: &Context<Self>) {
        let cut = cx.try_global::<CutMark>();
        let version = cut.map_or(0, |c| c.version);
        let key = (
            version,
            self.core.content().index_stamp().load,
            self.core.content().index_stamp().epoch,
            self.core.listing().len(),
        );
        if self.cut.key == key {
            return;
        }
        self.cut.key = key;
        self.cut.items.clear();
        let Some(cut) = cut else { return };
        if cut.names.is_empty() {
            return;
        }
        if self.finding.in_search() {
            self.cut_in_results(cut);
            return;
        }
        let case = filemar_platform::current().path_case();
        if case.path_key(&cut.folder) != case.path_key(self.core.folder()) {
            return;
        }
        for i in self.core.listing().ixs() {
            if cut.names.contains(self.core.listing().name(i)) {
                self.cut.items.insert(i);
            }
        }
    }

    /// Opacity of an item: hidden, cut, unreachable (network drives in This PC) and (while comparing) unchanged
    /// items are faded.
    pub(super) fn fade(&self, item: ItemIx, it: &FileItem) -> f32 {
        self.info().fade(&self.core, item, it)
    }

    /// A file drag is over the window at `pos` (window coordinates): returns the folder a drop would go to – a
    /// folder item under the pointer (highlighted), otherwise the shown folder – or `None` when the list refuses
    /// (read-only folder, a dragged folder onto itself, pointer outside the list). Scrolls near the top and
    /// bottom edge. Call [`Self::drag_left`] when the drag leaves or ends.
    pub(crate) fn drop_target(
        &mut self,
        pos: gpui::Point<gpui::Pixels>,
        dragged: &[PathBuf],
        cx: &mut Context<Self>,
    ) -> Option<PathBuf> {
        let p = V2::from_point(pos);
        let row = self.core.viewport_mut().take_drop_row();
        let over = match self.is_read_only() {
            true => DragOver { target: None, changed: self.with_view(cx, |v, vcx, cx| v.drag_left(vcx, cx)) },
            false => self.with_view(cx, |v, vcx, cx| v.drag_over(vcx, p, dragged, cx)),
        };
        if over.changed || self.core.viewport().drop_row() != row {
            cx.notify();
        }
        over.target
    }

    /// The drag left the list or ended: no drop highlight.
    pub(crate) fn drag_left(&mut self, cx: &mut Context<Self>) {
        if self.core.viewport_mut().take_drop_row().is_some() | self.with_view(cx, |v, vcx, cx| v.drag_left(vcx, cx)) {
            cx.notify();
        }
    }
}

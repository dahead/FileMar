//! Drag & drop in the file list, list side: starting a drag of the selection ([`ListEvent::StartDrag`] – the window
//! hands it to the native drag & drop), the list as a drop target ([`FileList::drop_target`]: a folder item under
//! the pointer, otherwise the shown folder) with scrolling at the edges, and the opacity of items (cut items are faded).

use super::FileList;
use super::geom::V2;
use super::view::DragOver;
use filemar_fs::listing::FileItem;
use filemar_fs::listing::ItemIx;
use gpui::Context;
use std::path::PathBuf;

impl FileList {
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

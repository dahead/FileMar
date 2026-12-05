//! Drag & drop in the file list, list side: starting a drag of the selection ([`ListEvent::StartDrag`] – the window
//! hands it to the native drag & drop), the list as a drop target ([`FileList::drop_target`]: a folder item under
//! the pointer, otherwise the shown folder) with scrolling at the edges, and the opacity of items (cut items are faded).

use super::FileList;
use crate::list::view_states::ViewStates;
use filemar_fs::path::Place;
use filemar_ui_base::geom::V2;
use filemar_view::view_roles::DragOver;
use gpui::Context;
use std::path::PathBuf;

impl FileList {
    /// A file drag is over the window at `pos` (window coordinates): returns the folder a drop would go to – a
    /// folder item under the pointer (highlighted), otherwise the shown folder – or `None` when the list refuses
    /// (read-only folder, a dragged folder onto itself, pointer outside the list). Scrolls near the top and
    /// bottom edge. Call [`Self::drag_left`] when the drag leaves or ends.
    pub(in crate::list) fn drop_target(
        &mut self,
        views: &mut ViewStates,
        pos: gpui::Point<gpui::Pixels>,
        dragged: &[PathBuf],
        cx: &mut Context<Self>,
    ) -> Option<PathBuf> {
        let p = V2::from_point(pos);
        let row = self.core.viewport_mut().take_drop_row();
        let over = match self.core.place().is_some_and(Place::takes_items) {
            true => self.with_view(views, cx, |v, vcx, cx| v.drag_over(vcx, p, dragged, cx)),
            false => DragOver { target: None, changed: self.with_view(views, cx, |v, vcx, cx| v.drag_left(vcx, cx)) },
        };
        if over.changed || self.core.viewport().drop_row() != row {
            cx.notify();
        }
        over.target
    }

    /// The drag left the list or ended: no drop highlight.
    pub(in crate::list) fn drag_left(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        if self.core.viewport_mut().take_drop_row().is_some()
            | self.with_view(views, cx, |v, vcx, cx| v.drag_left(vcx, cx))
        {
            cx.notify();
        }
    }
}

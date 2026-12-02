//! The list's element as GPUI drag source and drop target: the listeners are the pane's, as finding the drop's folder
//! asks the shown view; the list keeps what it knows of the drag (`ops_api.rs`).

use super::ListPane;
use crate::drop::{Drag, DragSource, FileDrag};
use gpui::{
    App, Context, Div, DragMoveEvent, ExternalPaths, InteractiveElement as _, Stateful, StatefulInteractiveElement as _,
};
use std::path::PathBuf;

impl ListPane {
    /// The list element as drag source (a press on an item drags the selection) and drop target (a folder item
    /// under the pointer, else the shown folder).
    pub(super) fn drag_and_drop(&self, el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        el.on_drag(self.list.read(cx).file_drag().clone(), crate::drop::start_drag(cx.entity()))
            .external_drag_payload::<FileDrag>(crate::drop::external_payload)
            .on_drag_move::<FileDrag>(cx.listener(|pane, e: &DragMoveEvent<FileDrag>, window, cx| {
                if let Some(d) = e.drag(cx).current() {
                    let views = &mut pane.views;
                    pane.list.update(cx, |l, cx| l.track_drop(views, &d, e.event.position, window, cx));
                }
            }))
            .on_drag_move::<ExternalPaths>(cx.listener(|pane, e: &DragMoveEvent<ExternalPaths>, window, cx| {
                let d = Drag::external(e.drag(cx), cx);
                let views = &mut pane.views;
                pane.list.update(cx, |l, cx| l.track_drop(views, &d, e.event.position, window, cx));
            }))
            .on_drop::<FileDrag>(cx.listener(|pane, drag: &FileDrag, window, cx| {
                let views = &mut pane.views;
                let folder = pane.list.update(cx, |l, cx| l.take_drop(views, cx));
                if let (Some(d), Some(folder)) = (drag.current(), folder) {
                    crate::drop::drop_into(&d, folder, window, cx);
                }
            }))
            .on_drop::<ExternalPaths>(cx.listener(|pane, paths: &ExternalPaths, window, cx| {
                let views = &mut pane.views;
                let folder = pane.list.update(cx, |l, cx| l.take_drop(views, cx));
                if let Some(folder) = folder {
                    let d = Drag::external(paths, cx);
                    crate::drop::drop_into(&d, folder, window, cx);
                }
            }))
    }
}

impl DragSource for ListPane {
    fn drag_items(&self, cx: &App) -> (Vec<(PathBuf, bool)>, bool) {
        self.list.read(cx).drag_items(&self.views)
    }
}

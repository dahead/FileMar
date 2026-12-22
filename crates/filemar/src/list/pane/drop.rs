//! The list's element as GPUI drag source and drop target: the listeners are the pane's, as finding where a drop goes
//! asks the shown view; the list keeps what it knows of the drag.

use super::ListPane;
use crate::drop::{Drag, DragSource, Dragged, FileDrag};
use gpui::{
    App, Context, Div, DragMoveEvent, ExternalPaths, InteractiveElement as _, Stateful, StatefulInteractiveElement as _,
};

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
                if crate::drop::carries_tabs(e.drag(cx), cx) {
                    return;
                }
                let d = Drag::external(e.drag(cx), cx);
                let views = &mut pane.views;
                pane.list.update(cx, |l, cx| l.track_drop(views, &d, e.event.position, window, cx));
            }))
            .on_drop::<FileDrag>(cx.listener(|pane, drag: &FileDrag, window, cx| {
                let views = &mut pane.views;
                let goal = pane.list.update(cx, |l, cx| l.take_drop(views, cx));
                if let (Some(d), Some(goal)) = (drag.current(), goal) {
                    goal.take(&d, window, cx);
                }
            }))
            .on_drop::<ExternalPaths>(cx.listener(|pane, paths: &ExternalPaths, window, cx| {
                let views = &mut pane.views;
                let goal = pane.list.update(cx, |l, cx| l.take_drop(views, cx));
                if let Some(goal) = goal {
                    goal.take(&Drag::external(paths, cx), window, cx);
                }
            }))
    }
}

impl DragSource for ListPane {
    fn dragged(&self, cx: &App) -> Dragged {
        self.list.read(cx).dragged(&self.views)
    }
}

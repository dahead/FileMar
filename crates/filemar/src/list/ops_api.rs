//! What the file operations need from the list beyond its own API: the selection with folder flags, a reload that
//! selects an item, and the list as GPUI drag source and drop target (`crate::drop`).

use super::FileList;
use crate::drop::{Drag, FileDrag};
use gpui::{
    Context, Div, DragMoveEvent, ExternalPaths, InteractiveElement as _, Pixels, Point, Stateful,
    StatefulInteractiveElement as _, Window,
};
use std::ffi::OsString;
use std::path::PathBuf;

impl FileList {
    /// The selected items with their folder flag, in view order.
    pub fn selected_items(&self) -> Vec<(PathBuf, bool)> {
        self.sel
            .in_order(&self.view)
            .map(|i| (self.item_path(i as usize), self.listing.item(i as usize).is_dir()))
            .collect()
    }

    /// Names of the selected items (whether each is a folder), in view order, without building paths.
    pub fn selected_names(&self) -> impl Iterator<Item = (&str, bool)> {
        self.sel.in_order(&self.view).map(|i| (self.listing.name(i as usize), self.listing.item(i as usize).is_dir()))
    }

    /// Reads the folder again and puts the cursor on `select` once it is read (pasted, extracted items).
    pub fn refresh_selecting(&mut self, select: Option<OsString>, cx: &mut Context<Self>) {
        self.refresh(cx);
        if let Some(name) = select {
            self.reselect_names(vec![name.to_string_lossy().into_owned()]);
        }
    }

    /// The list element as drag source (a press on an item drags the selection) and drop target (a folder item
    /// under the pointer, else the shown folder; see [`FileList::drop_target`]).
    pub(super) fn drag_and_drop(&self, el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        el.on_drag(self.file_drag.clone(), crate::drop::start_drag(cx.entity()))
            .external_drag_payload::<FileDrag>(crate::app::external_payload)
            .on_drag_move::<FileDrag>(cx.listener(|list, e: &DragMoveEvent<FileDrag>, window, cx| {
                if let Some(d) = e.drag(cx).current() {
                    list.track_drop(&d, e.event.position, window, cx);
                }
            }))
            .on_drag_move::<ExternalPaths>(cx.listener(|list, e: &DragMoveEvent<ExternalPaths>, window, cx| {
                let d = Drag::external(e.drag(cx), cx);
                list.track_drop(&d, e.event.position, window, cx);
            }))
            .on_drop::<FileDrag>(cx.listener(|list, drag: &FileDrag, window, cx| {
                let folder = list.drop_folder.take();
                list.drag_left(cx);
                if let (Some(d), Some(folder)) = (drag.current(), folder) {
                    crate::drop::drop_into(&d, folder, window, cx);
                }
            }))
            .on_drop::<ExternalPaths>(cx.listener(|list, paths: &ExternalPaths, window, cx| {
                let folder = list.drop_folder.take();
                list.drag_left(cx);
                if let Some(folder) = folder {
                    let d = Drag::external(paths, cx);
                    crate::drop::drop_into(&d, folder, window, cx);
                }
            }))
    }

    fn track_drop(&mut self, d: &Drag, pos: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.drop_target(pos, &d.paths, cx);
        if let Some(folder) = &folder {
            crate::drop::hover_folder(d, folder, window);
        }
        self.drop_folder = folder;
    }
}

impl crate::drop::DragSource for FileList {
    /// Only a press on an item drags (a press on the background draws the rubber band): otherwise the drag is
    /// empty and every drop target ignores it.
    fn drag_items(&self, _: &gpui::App) -> (Vec<(PathBuf, bool)>, bool) {
        // A plugin's nodes are dragged only among themselves, where their types allow a copy or a move.
        let nodes = self.selection_summary().virtual_entries > 0;
        if !self.pointer.drag_armed || (nodes && self.drag_nodes().is_none()) {
            return (Vec::new(), false);
        }
        (self.selected_items(), !nodes && !self.may_change_selected(filemar_plugin_api::abi::CAN_MOVE))
    }

    fn drag_nodes(&self) -> Option<crate::drop::NodeDrag> {
        use filemar_plugin_api::abi::{CAN_COPY, CAN_MOVE};
        let (can_copy, can_move) = (self.selected_nodes_can(CAN_COPY), self.selected_nodes_can(CAN_MOVE));
        let (copy_out, move_out) = (self.selected_nodes_go_out(false), self.selected_nodes_go_out(true));
        let drag = crate::drop::NodeDrag { can_copy, can_move, copy_out, move_out };
        (can_copy || can_move || copy_out).then_some(drag)
    }
}

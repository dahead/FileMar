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
    /// The list's own come first, then those below the shown folder (the library's books on subfolder shelves).
    pub(crate) fn selected_items(&self) -> Vec<(PathBuf, bool)> {
        let mut items: Vec<(PathBuf, bool)> = self
            .core
            .sel()
            .in_order(self.core.shown().view())
            .map(|i| (self.item_path(i), self.core.listing().item(i).is_dir()))
            .collect();
        items.extend(self.core.deep().items());
        items
    }

    /// Names of the selected items (whether each is a folder), in view order, without building paths.
    pub(crate) fn selected_names(&self) -> impl Iterator<Item = (&str, bool)> {
        let own = self.core.sel().in_order(self.core.shown().view());
        own.map(|i| (self.core.listing().name(i), self.core.listing().item(i).is_dir())).chain(self.core.deep().names())
    }

    /// Reads the folder again and puts the cursor on `select` once it is read (pasted, extracted items).
    pub(crate) fn refresh_selecting(&mut self, select: Option<OsString>, cx: &mut Context<Self>) {
        self.refresh(cx);
        if let Some(name) = select {
            self.reselect_names(vec![name.to_string_lossy().into_owned()]);
        }
    }

    /// The list element as drag source (a press on an item drags the selection) and drop target (a folder item
    /// under the pointer, else the shown folder; see [`FileList::drop_target`]).
    pub(super) fn drag_and_drop(&self, el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        el.on_drag(self.interaction.file_drag().clone(), crate::drop::start_drag(cx.entity()))
            .external_drag_payload::<FileDrag>(crate::drop::external_payload)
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
                let folder = list.interaction.take_drop_folder();
                list.drag_left(cx);
                if let (Some(d), Some(folder)) = (drag.current(), folder) {
                    crate::drop::drop_into(&d, folder, window, cx);
                }
            }))
            .on_drop::<ExternalPaths>(cx.listener(|list, paths: &ExternalPaths, window, cx| {
                let folder = list.interaction.take_drop_folder();
                list.drag_left(cx);
                if let Some(folder) = folder {
                    let d = Drag::external(paths, cx);
                    crate::drop::drop_into(&d, folder, window, cx);
                }
            }))
    }

    fn track_drop(&mut self, d: &Drag, pos: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.drop_target(pos, d.paths(), cx);
        if let Some(folder) = &folder {
            crate::drop::hover_folder(d, folder, window, cx);
        }
        self.interaction.set_drop_folder(folder);
    }
}

impl crate::drop::DragSource for FileList {
    /// Only a press on an item drags (a press on the background draws the rubber band): otherwise the drag is
    /// empty and every drop target ignores it.
    fn drag_items(&self, _: &gpui::App) -> (Vec<(PathBuf, bool)>, bool) {
        if !self.core.pointer().drag_armed {
            return (Vec::new(), false);
        }
        // Picked items of a drawn view (deeper than the shown folder) drag themselves.
        if self.has_picked() {
            return (self.picked_items(), false);
        }
        // Read-only views of real files (tags, compare results) drag the files themselves.
        (self.selected_items(), self.core.place().kind().in_archive())
    }
}

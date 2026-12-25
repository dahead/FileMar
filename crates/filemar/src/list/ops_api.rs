//! What the file operations need from the list beyond its own API: the selection with folder flags, a reload that
//! selects an item, and the list's side of the drag source and drop target (`crate::drop`; the element's listeners
//! are the pane's).

use super::FileList;
use crate::drop::{Drag, Dragged, DropGoal, FileDrag};
use crate::list::view_states::ViewStates;
use filemar_fs::listing::{FileType, ItemIx};
use filemar_fs::path::ItemPath;
use filemar_fs::path::{Item, Place};
use gpui::{Context, Pixels, Point, Window};
use std::collections::HashSet;
use std::ffi::OsString;
use std::path::PathBuf;

impl FileList {
    /// The selected items in view order, a name the folder lists twice once. The list's own come first, then those below the shown folder (the library's
    /// books on subfolder shelves).
    pub(in crate::list) fn selected_items(&self) -> Vec<Item> {
        let listing = self.core.listing();
        // A folder that lists a name twice: each name once, so no file operation gets the same file twice.
        let mut names = HashSet::new();
        let once = |i: &ItemIx| !listing.has_fs_errors() || names.insert(listing.os_name(*i));
        let mut items: Vec<Item> = self
            .core
            .sel()
            .in_order(self.core.shown().view())
            .filter(once)
            .map(|i| Item::new(self.item_path(i), listing.item(i).kind()))
            .collect();
        items.extend(self.core.deep().items());
        items
    }

    /// The types of the selected items, in view order, without building paths.
    pub(crate) fn selected_types(&self) -> impl Iterator<Item = FileType> {
        let own = self.core.sel().in_order(self.core.shown().view());
        own.map(|i| self.core.listing().file_type(i)).chain(self.core.deep().types())
    }

    /// The list's tab gave way to another one: the views hear that they are on screen no more.
    pub(in crate::list) fn tab_hidden(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        self.broadcast(views, filemar_view::view_roles::ListChange::Hidden, cx);
    }

    /// File operations changed `folders`: search hits, the compare view, the items selected below the shown folder
    /// and the views' scanned subfolders follow. The shown folder is read again when it is one of them and has no
    /// watcher (a server, the trash); a watched folder follows through its watcher.
    pub(in crate::list) fn files_changed(
        &mut self,
        views: &mut ViewStates,
        folders: &[PathBuf],
        cx: &mut Context<Self>,
    ) {
        self.recheck_results(folders);
        self.recheck_compared(folders, cx);
        // File operations name their folders as paths, on this computer or on a server.
        let changed: Vec<ItemPath> = folders.iter().filter_map(|f| crate::archive::item_path(f)).collect();
        self.broadcast(views, filemar_view::view_roles::ListChange::FoldersChanged(&changed), cx);
        self.deep_recheck(folders);
        // A place without a watcher: a server folder, the trash.
        if matches!(self.core.place(), Some(Place::Remote(_) | Place::Trash)) {
            let case = filemar_platform::current().path_case();
            let shown = case.path_key(self.core.folder());
            if folders.iter().any(|f| case.path_key(f) == shown) {
                self.refresh_selecting(None, cx);
            }
        }
    }

    /// Reads the folder again and puts the cursor on `select` once it is read (pasted, extracted items).
    pub(crate) fn refresh_selecting(&mut self, select: Option<OsString>, cx: &mut Context<Self>) {
        self.refresh(cx);
        if let Some(name) = select {
            self.reselect_names(vec![name]);
        }
    }

    /// What a drag of the selection carries ([`crate::drop::FileDrag`]).
    pub(in crate::list) fn file_drag(&self) -> &FileDrag {
        self.interaction.file_drag()
    }

    /// A drag moved over the list at `pos`: where a drop would go (something in the view that takes the items itself,
    /// else a folder item under the pointer or the shown folder, see [`FileList::drop_target`]) is hovered and kept
    /// for the drop.
    pub(in crate::list) fn track_drop(
        &mut self,
        views: &mut ViewStates,
        d: &Drag,
        pos: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let goal = match self.taker_at(views, pos, d.sources(), cx) {
            Some(taker) => {
                self.drag_left(views, cx);
                Some(DropGoal::Taker(taker))
            }
            None => {
                let folder = self.drop_target(views, pos, d.sources(), cx);
                folder.map(crate::archive::settle).map(DropGoal::Folder)
            }
        };
        if let Some(goal) = &goal {
            goal.hover(d, window, cx);
        }
        self.interaction.set_drop_goal(goal);
    }

    /// Something was dropped on the list: where it goes, if it goes anywhere; the drag's marks go.
    pub(in crate::list) fn take_drop(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) -> Option<DropGoal> {
        let goal = self.interaction.take_drop_goal();
        self.drag_left(views, cx);
        goal
    }

    /// What a drag of the list carries. Only a press on an item drags (a press on the background draws the rubber
    /// band): otherwise the drag carries nothing.
    pub(in crate::list) fn dragged(&self, views: &ViewStates) -> Dragged {
        if !self.core.pointer().drag_armed {
            return Dragged::nothing();
        }
        // Picked items of a drawn view (deeper than the shown folder) drag themselves.
        if self.has_view_targets(views) {
            let targets = self.targets(views);
            return match targets.folder {
                Some(Place::Archive(_)) => Dragged::archive(targets.items),
                _ => Dragged::places(targets.items),
            };
        }
        // Read-only views of real files (tags, compare results) drag the files themselves.
        match self.core.place() {
            Some(Place::Archive(_)) => Dragged::archive(self.selected_items()),
            _ => Dragged::places(self.selected_items()),
        }
    }
}

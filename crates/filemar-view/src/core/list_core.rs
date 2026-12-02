//! The part of a list that the views read and change: the shown place and mode, and its parts – the items
//! ([`Content`]), which of them are shown in which order ([`Shown`]), the selection, the geometry of the last paint
//! ([`Viewport`]), the pointer – and the channel of the views' workers. The rest of the app's `FileList` (loading,
//! caching, grouping, marks, search) stays out of the views' reach.

use super::content::Content;
use super::shown::Shown;
use super::viewport::Viewport;
use crate::built::ViewStamp;
use crate::deep::DeepSelection;
use crate::pointer::PointerState;
use crate::view_link::{ViewId, ViewLink, ViewSender};
use filemar_core::settings::ModeId;
use filemar_fs::listing::{FolderPlacement, Listing, Selection, SortOrder};
use filemar_fs::path::{Place, PlaceRules};
use filemar_ui_base::geom::V2;
use filemar_ui_base::theme::Palette;
use gpui::{EntityId, FocusHandle};
use std::path::{Path, PathBuf};

pub struct ListCore {
    /// The shown place: read through [`Self::folder`] / [`Self::place`], set only through [`Self::set_folder`], so
    /// the path and its kind stay in step.
    folder: Place,
    /// Changed only by `FileList::switch_mode` (the app's `list/view.rs`), through [`Self::replace_mode`].
    mode: ModeId,
    content: Content,
    shown: Shown,
    sel: Selection,
    /// Items selected below the shown folder (the library's books on subfolder shelves), beside `sel`.
    deep: DeepSelection,
    viewport: Viewport,
    pointer: PointerState,
    /// The channel of the views' own worker messages.
    views: ViewLink,
    focus: FocusHandle,
    /// The list's entity, which a view names when it waits for icons (`Icons::wait`).
    list: EntityId,
    /// The palette of the last render.
    palette: &'static Palette,
}

/// The items, the shown order and the selection at once, for a call that reads one while it changes another.
pub struct Parts<'a> {
    pub content: &'a mut Content,
    pub shown: &'a mut Shown,
    pub sel: &'a mut Selection,
}

impl ListCore {
    pub fn new(
        mode: ModeId,
        sort: SortOrder,
        show_hidden: bool,
        folders: FolderPlacement,
        views: ViewLink,
        focus: FocusHandle,
        list: EntityId,
    ) -> Self {
        ListCore {
            folder: Place::default(),
            mode,
            content: Content::default(),
            shown: Shown::new(sort, show_hidden, folders),
            sel: Selection::default(),
            deep: DeepSelection::default(),
            viewport: Viewport::default(),
            pointer: PointerState::default(),
            views,
            focus,
            list,
            palette: filemar_ui_base::theme::palettes::light(),
        }
    }

    /// The list's entity, for icon waits.
    pub fn list_id(&self) -> EntityId {
        self.list
    }

    pub fn content(&self) -> &Content {
        &self.content
    }

    pub fn content_mut(&mut self) -> &mut Content {
        &mut self.content
    }

    /// The shown folder's items.
    pub fn listing(&self) -> &Listing {
        self.content.listing()
    }

    pub fn shown(&self) -> &Shown {
        &self.shown
    }

    pub fn shown_mut(&mut self) -> &mut Shown {
        &mut self.shown
    }

    pub fn sel(&self) -> &Selection {
        &self.sel
    }

    pub fn sel_mut(&mut self) -> &mut Selection {
        &mut self.sel
    }

    pub fn deep(&self) -> &DeepSelection {
        &self.deep
    }

    pub fn deep_mut(&mut self) -> &mut DeepSelection {
        &mut self.deep
    }

    pub fn viewport(&self) -> &Viewport {
        &self.viewport
    }

    pub fn viewport_mut(&mut self) -> &mut Viewport {
        &mut self.viewport
    }

    pub fn pointer(&self) -> &PointerState {
        &self.pointer
    }

    pub fn pointer_mut(&mut self) -> &mut PointerState {
        &mut self.pointer
    }

    /// The items, the shown order and the selection at once (one changed while another is read).
    pub fn parts(&mut self) -> Parts<'_> {
        Parts { content: &mut self.content, shown: &mut self.shown, sel: &mut self.sel }
    }

    /// The sending end for the worker messages of view `view`.
    pub fn view_sender(&self, view: ViewId) -> ViewSender {
        self.views.sender(view)
    }

    pub fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    /// The palette of the last render.
    pub fn palette(&self) -> &'static Palette {
        self.palette
    }

    pub fn set_palette(&mut self, palette: &'static Palette) {
        self.palette = palette;
    }

    /// The shown folder's path.
    pub fn folder(&self) -> &Path {
        self.folder.path()
    }

    /// The shown folder with its kind.
    pub fn place(&self) -> &Place {
        &self.folder
    }

    /// Shows `folder` from now on: the only place the folder changes.
    pub fn set_folder(&mut self, folder: Place) {
        self.folder = folder;
    }

    /// The shown folder, leaving none (the list's items go to the cache).
    pub fn take_folder(&mut self) -> PathBuf {
        std::mem::take(&mut self.folder).into_path()
    }

    /// Parses the folder again: the folder reader learned whether a name like `backup.zip` is an archive or a real
    /// folder. Returns whether its kind changed.
    pub fn reparse_folder(&mut self, rules: &dyn PlaceRules) -> bool {
        let folder = std::mem::take(&mut self.folder);
        let before = folder.kind().clone();
        self.folder = folder.reparse(rules);
        *self.folder.kind() != before
    }

    pub fn mode(&self) -> ModeId {
        self.mode
    }

    /// Sets the mode and returns the one before; only `FileList::switch_mode` calls this, so it runs the views'
    /// enter and leave.
    pub fn replace_mode(&mut self, mode: ModeId) -> ModeId {
        std::mem::replace(&mut self.mode, mode)
    }

    /// Whether items are selected: the list's own, or (the library) below the shown folder.
    pub fn has_selection(&self) -> bool {
        self.sel.count() > 0 || !self.deep.is_empty()
    }

    /// What the shown items are now.
    pub fn view_stamp(&self) -> ViewStamp {
        ViewStamp { index: self.content.index_stamp(), view: self.shown.version() }
    }

    /// Below the start of the cursor item in the list's grid, if it is in view.
    pub fn cursor_anchor(&self) -> Option<gpui::Point<gpui::Pixels>> {
        let cursor = self.sel.cursor()?;
        let row = filemar_fs::listing::row_of(self.shown.view(), cursor)?;
        self.viewport.row_anchor(row).map(V2::to_point)
    }
}

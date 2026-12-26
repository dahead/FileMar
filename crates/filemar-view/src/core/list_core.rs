//! The part of a list that the views read and change: the shown place and mode, and its parts – the items
//! ([`Content`]), which of them are shown in which order ([`Shown`]), the selection, the geometry of the last paint
//! ([`Viewport`]), the pointer – and the channel of the views' workers. The rest of the app's `FileList` (loading,
//! caching, grouping, marks, search) stays out of the views' reach.
//!
//! The items, their order and the selection depend on one another, so they are read-only here and change only through
//! the core's operations (`core::items`, and [`ListCore::select`] for the user's gestures). The viewport, the pointer
//! and the selection below the folder depend on nothing else in the core (the last paint's geometry, a gesture in
//! progress, the library's books), so the views change them directly (`viewport_mut`, `pointer_mut`, `deep_mut`).

use super::content::Content;
use super::shown::Shown;
use super::viewport::Viewport;
use crate::built::ViewStamp;
use crate::deep::DeepSelection;
use crate::pointer::PointerState;
use crate::view_link::{ViewLink, ViewSender};
use filemar_core::settings::ModeId;
use filemar_core::settings::SortOrder;
use filemar_core::settings::ViewId;
use filemar_fs::listing::{FolderPlacement, Listing, Selection, Visibility};
use filemar_fs::path::{LocalPath, Place};
use filemar_ui_base::geom::{self, Rect, V2};
use filemar_ui_base::theme::Palette;
use gpui::{EntityId, FocusHandle};
use std::path::{Path, PathBuf};

pub struct ListCore {
    /// The shown place: none before the first one and while search results stand for no place. Set only through
    /// [`Self::set_place`], so its text ([`Self::folder`]) stays in step.
    place: Option<Place>,
    /// The place's text form, empty without a place: what the views still read as the shown folder's path.
    folder: PathBuf,
    /// Changed only by the app's `FileList::switch_mode`, through [`Self::replace_mode`].
    mode: ModeId,
    pub(super) content: Content,
    pub(super) shown: Shown,
    pub(super) sel: Selection,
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

impl ListCore {
    pub fn new(
        mode: ModeId,
        sort: SortOrder,
        visibility: Visibility,
        folders: FolderPlacement,
        views: ViewLink,
        focus: FocusHandle,
        list: EntityId,
    ) -> Self {
        ListCore {
            place: None,
            folder: PathBuf::new(),
            mode,
            content: Content::default(),
            shown: Shown::new(sort, visibility, folders),
            sel: Selection::default(),
            deep: DeepSelection::default(),
            viewport: Viewport::default(),
            pointer: PointerState::default(),
            views,
            focus,
            list,
            palette: &filemar_ui_base::theme::Palette::LIGHT,
        }
    }

    /// The list's entity, for icon waits.
    pub fn list_id(&self) -> EntityId {
        self.list
    }

    pub fn content(&self) -> &Content {
        &self.content
    }

    /// The shown folder's items.
    pub fn listing(&self) -> &Listing {
        self.content.listing()
    }

    pub fn shown(&self) -> &Shown {
        &self.shown
    }

    pub fn sel(&self) -> &Selection {
        &self.sel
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

    /// The shown place's text form as a path (empty without a place), for the views that join item names to it.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The shown place; none before the first one and while search results stand for no place.
    pub fn place(&self) -> Option<&Place> {
        self.place.as_ref()
    }

    /// Whether there is a shown place and `test` holds for it (`Place::takes_items`, `Place::items_local`, …).
    pub fn place_is(&self, test: impl FnOnce(&Place) -> bool) -> bool {
        self.place.as_ref().is_some_and(test)
    }

    /// The shown folder on this computer ([`Place::local_folder`]).
    pub fn local_folder(&self) -> Option<&LocalPath> {
        self.place.as_ref()?.local_folder()
    }

    /// The place "Up" leads to ([`Place::parent`]).
    pub fn parent(&self, drives_in_this_pc: bool) -> Option<Place> {
        self.place.as_ref()?.parent(drives_in_this_pc)
    }

    /// Shows `place` from now on: the only place the shown place changes.
    pub fn set_place(&mut self, place: Option<Place>) {
        self.folder = place.as_ref().map(Place::to_path).unwrap_or_default();
        self.place = place;
    }

    /// The shown place, leaving none (the list's items go to the cache).
    pub fn take_place(&mut self) -> Option<Place> {
        self.folder = PathBuf::new();
        self.place.take()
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

    /// Where the selected items in view are drawn in the list's grid (window coordinates).
    pub fn selected_rects(&self) -> Vec<Rect> {
        let view = self.shown.view();
        let (layout, origin, body) = (self.viewport.layout(), self.viewport.origin(), self.viewport.body());
        layout
            .visible(self.viewport.seen(), view.len())
            .filter(|row| view.get(row.as_usize()).is_some_and(|&item| self.sel.is_selected(item)))
            .map(|row| layout.item_rect(row).translate(origin).intersect(body))
            .filter(Rect::is_positive)
            .collect()
    }

    /// Where the column header over the list's grid is drawn (window coordinates); empty without one.
    pub fn header_rect(&self) -> Rect {
        let body = self.viewport.body();
        Rect::from_min_max(self.viewport.grid_origin(self.mode), geom::v2(body.right(), body.top()))
    }

    /// Below the start of the cursor item in the list's grid, if it is in view.
    pub fn cursor_anchor(&self) -> Option<gpui::Point<gpui::Pixels>> {
        let cursor = self.sel.cursor()?;
        let row = filemar_fs::listing::row_of(self.shown.view(), cursor)?;
        self.viewport.row_anchor(row).map(V2::to_point)
    }
}

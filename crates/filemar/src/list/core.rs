//! The part of a list that the views read and change: the shown items, their order and stamps, the selection, the
//! geometry of the last paint and the channel to the workers. The rest of [`super::FileList`] (loading, caching,
//! grouping, marks, search) stays out of the views' reach.

use super::content::IconGeneration;
use super::geom::{self, V2};
use super::layout::Layout;
use super::loader::Wake;
use super::receive::Async;
use super::selection::Selection;
use super::{deep, pointer, scroll};
use crate::theme::Palette;
use filemar_core::listing::Listing;
use filemar_core::listing::sort::SortOrder;
use filemar_core::settings::ViewMode;
use filemar_platform::Platform;
use gpui::FocusHandle;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Sender;

pub(super) struct ListCore {
    pub platform: &'static dyn Platform,
    pub folder: PathBuf,
    /// Changed only by `FileList::switch_mode` (`view.rs`), through [`Self::replace_mode`].
    mode: ViewMode,
    /// The shown folder's items; shared so a worker can read it without a copy (comparing the two lists). Change it
    /// only through `listing_mut` / `set_listing` (`content.rs`), which keep the versions below.
    pub listing: Arc<Listing>,
    /// Bumped whenever the items change (in place or replaced).
    pub content_version: u64,
    /// Bumped whenever item indices stop meaning the same items (a listing with other names replaced it).
    pub index_epoch: u64,
    /// Shown items in order (hidden and filtered items removed; grouped in details with "Group by").
    pub view: Vec<u32>,
    pub sel: Selection,
    /// Items selected below the shown folder (the library's books on subfolder shelves), beside `sel`.
    pub deep: deep::DeepSelection,
    pub sort: SortOrder,
    pub show_hidden: bool,
    /// Bumped whenever the shown items change (sorting, filtering, new items).
    pub view_version: u64,
    /// Geometry of the last paint, for keyboard navigation and the rename field.
    pub layout: Layout,
    /// Window position of the content origin (scrolled) in the last paint.
    pub origin: V2,
    /// The list's body in window coordinates (below the header in the details view) in the last paint.
    pub body: geom::Rect,
    pub scroll: scroll::ScrollState,
    /// The keyboard was used last: show the focus ring on the cursor item.
    pub keyboard_focus: bool,
    /// The other half of the shown split view: its selection is drawn in the inactive (gray) color.
    pub inactive: bool,
    pub pointer: pointer::PointerState,
    /// Row of the folder item a drag is over (drawn as the drop target).
    pub drop_row: Option<usize>,
    /// Time of the last edge-scroll step of a drag over the list.
    pub drag_tick: Option<std::time::Instant>,
    pub async_tx: Sender<Async>,
    /// Bumped whenever other items are shown (navigation, reload).
    pub load_generation: u64,
    /// Generation of the icon requests for the shown items and the load generation it is for.
    pub icon_generation: IconGeneration,
    pub focus: FocusHandle,
    /// Called by worker threads; wakes the foreground task that takes their results.
    pub wake: Wake,
    /// The palette of the last render.
    pub palette: &'static Palette,
}

impl ListCore {
    pub fn new(
        platform: &'static dyn Platform,
        mode: ViewMode,
        sort: SortOrder,
        show_hidden: bool,
        async_tx: Sender<Async>,
        wake: Wake,
        focus: FocusHandle,
    ) -> Self {
        ListCore {
            platform,
            folder: PathBuf::new(),
            mode,
            listing: Arc::default(),
            content_version: 0,
            index_epoch: 0,
            view: Vec::new(),
            sel: Selection::default(),
            deep: Default::default(),
            sort,
            show_hidden,
            view_version: 0,
            layout: Layout::details(0.0, crate::theme::metrics::ICON_SMALL, Arc::from(Vec::new())),
            origin: V2::ZERO,
            body: geom::Rect::default(),
            scroll: Default::default(),
            keyboard_focus: false,
            inactive: false,
            pointer: Default::default(),
            drop_row: None,
            drag_tick: None,
            async_tx,
            load_generation: 0,
            icon_generation: IconGeneration::NONE,
            focus,
            wake,
            palette: crate::theme::palettes::light(),
        }
    }

    pub fn mode(&self) -> ViewMode {
        self.mode
    }

    /// Sets the mode and returns the one before; only `FileList::switch_mode` calls this, so it runs the views'
    /// enter and leave.
    pub fn replace_mode(&mut self, mode: ViewMode) -> ViewMode {
        std::mem::replace(&mut self.mode, mode)
    }
}

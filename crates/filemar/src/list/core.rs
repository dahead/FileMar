//! The part of a list that the views read and change: the shown items, their order and stamps, the selection, the
//! geometry of the last paint and the channel to the workers. The rest of [`super::FileList`] (loading, caching,
//! grouping, marks, search) stays out of the views' reach.

use super::geom::{self, V2};
use super::layout::Layout;
use super::loader::Wake;
use super::receive::Async;
use super::selection::Selection;
use super::{content, deep, pointer, scroll};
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
    /// Changed only through `switch_mode` (`view.rs`).
    pub mode: ViewMode,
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
    pub icon_generation: content::IconGeneration,
    pub focus: FocusHandle,
    /// Called by worker threads; wakes the foreground task that takes their results.
    pub wake: Wake,
    /// The palette of the last render.
    pub palette: &'static Palette,
}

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
use crate::theme::metrics as m;
use filemar_core::listing::changes::NameIndex;
use filemar_core::listing::sort::SortOrder;
use filemar_core::listing::{ItemIx, Listing};
use filemar_core::place::Place;
use filemar_core::settings::ViewMode;
use filemar_core::virtual_folder;
use filemar_platform::ParentWindow;
use filemar_platform::Platform;
use gpui::FocusHandle;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::Instant;

/// Distance from the list edge in which a drag scrolls the list.
const DRAG_SCROLL_EDGE: f32 = 28.0;

pub(super) struct ListCore {
    pub platform: &'static dyn Platform,
    /// The shown place: read through [`Self::folder`] / [`Self::place`], set only through [`Self::set_folder`], so
    /// the path and its kind stay in step.
    folder: Place,
    /// Changed only by `FileList::switch_mode` (`view.rs`), through [`Self::replace_mode`].
    mode: ViewMode,
    /// The shown folder's items; shared so a worker can read it without a copy (comparing the two lists). Change it
    /// only through `listing_mut` / `set_listing` (`content.rs`), which keep the versions below.
    pub listing: Arc<Listing>,
    /// Name → item index for applying watcher changes; reset whenever the listing is replaced.
    pub names: NameIndex,
    /// Bumped whenever the items change (in place or replaced).
    pub content_version: u64,
    /// Bumped whenever item indices stop meaning the same items (a listing with other names replaced it). Within
    /// one epoch (and load) the listing only grows and its items are only marked removed, never taken out:
    /// `Listing` has no other changes, and `set_listing` keeps the epoch only for the same names (same length). So
    /// an index once valid stays in range while the [`super::content::IndexStamp`] is the same.
    pub index_epoch: u64,
    /// Shown items in order (hidden and filtered items removed; grouped in details with "Group by"): read through
    /// [`Self::view`], changed only through [`Self::view_mut`].
    view: Vec<ItemIx>,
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
    /// The shown items in order.
    pub fn view(&self) -> &[ItemIx] {
        &self.view
    }

    /// The shown items and the selection, to change the selection along them.
    pub fn view_and_sel(&mut self) -> (&[ItemIx], &mut Selection) {
        (&self.view, &mut self.sel)
    }

    /// How many items the shown items' storage holds (the memory budget).
    pub fn view_capacity(&self) -> usize {
        self.view.capacity()
    }

    /// The shown items for a change: bumps `view_version`, so what was built from them is built again.
    pub fn view_mut(&mut self) -> &mut Vec<ItemIx> {
        self.view_version += 1;
        &mut self.view
    }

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
            folder: Place::default(),
            mode,
            listing: Arc::default(),
            names: NameIndex::default(),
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

    /// The shown folder's path.
    pub fn folder(&self) -> &Path {
        self.folder.path()
    }

    /// The shown folder with its kind.
    pub fn place(&self) -> &Place {
        &self.folder
    }

    /// Shows `folder` from now on: the only place the folder changes; its kind is parsed here.
    pub fn set_folder(&mut self, folder: PathBuf) {
        self.folder = crate::archive::place(folder);
    }

    /// The shown folder, leaving none (the list's items go to the cache).
    pub fn take_folder(&mut self) -> PathBuf {
        std::mem::take(&mut self.folder).into_path()
    }

    /// Parses the folder again: the folder reader learned whether a name like `backup.zip` is an archive or a real
    /// folder. Returns whether its kind changed.
    pub fn reparse_folder(&mut self) -> bool {
        let folder = std::mem::take(&mut self.folder);
        let before = folder.kind().clone();
        self.folder = folder.reparse(&crate::archive::LearnedFolders);
        *self.folder.kind() != before
    }

    pub fn mode(&self) -> ViewMode {
        self.mode
    }

    /// Sets the mode and returns the one before; only `FileList::switch_mode` calls this, so it runs the views'
    /// enter and leave.
    pub fn replace_mode(&mut self, mode: ViewMode) -> ViewMode {
        std::mem::replace(&mut self.mode, mode)
    }

    /// Items inside a ZIP file (and virtual folders) cannot be changed.
    pub(super) fn is_read_only(&self) -> bool {
        crate::archive::in_archive(self.folder()) || filemar_core::virtual_folder::is_virtual(self.folder())
    }

    /// The folder is on a server: writable, but its items are not on this computer (no tags, media facts, folder
    /// sizes, links or thumbnails; opened through a temporary copy).
    pub(super) fn is_remote(&self) -> bool {
        filemar_core::remote::is_remote(self.folder())
    }

    /// The items are files on this computer that can be read and changed in place.
    pub(super) fn has_local_items(&self) -> bool {
        !self.is_read_only() && !self.is_remote()
    }

    /// The list shows the trash.
    pub(super) fn in_trash(&self) -> bool {
        virtual_folder::is_trash(self.folder())
    }

    /// The list shows the items carrying a tag.
    pub(super) fn in_tag_view(&self) -> bool {
        virtual_folder::tag_name(self.folder()).is_some()
    }

    /// The list shows the result of a comparison.
    pub(super) fn in_compare_view(&self) -> bool {
        virtual_folder::compare_job(self.folder()).is_some()
    }

    /// The list shows a saved search's view.
    pub(super) fn in_saved_search(&self) -> bool {
        virtual_folder::search_name(self.folder()).is_some()
    }

    /// The items can be renamed, deleted and cut: a writable folder, or a saved search's results (real files).
    pub(super) fn items_editable(&self) -> bool {
        !self.is_read_only() || self.in_saved_search()
    }

    /// The selected items can be deleted, cut and moved: they lie in a writable folder, or in a compare view (whose
    /// items are files with real paths).
    pub(super) fn items_removable(&self) -> bool {
        self.items_editable() || self.in_compare_view()
    }

    /// Whether items are selected: the list's own, or (the library) below the shown folder.
    pub(super) fn has_selection(&self) -> bool {
        self.sel.count() > 0 || !self.deep.is_empty()
    }

    /// Sends a result to the list from a worker thread.
    pub(super) fn sender(&self) -> impl Fn(Async) + Send + 'static {
        let (tx, wake) = (self.async_tx.clone(), self.wake.clone());
        move |result| {
            if tx.send(result).is_ok() {
                wake();
            }
        }
    }

    /// Tells the window (through the list) about saved changes of opened server files.
    pub(super) fn remote_edit_notify(&self) -> crate::remote_files::Notify {
        let (tx, wake) = (std::sync::Mutex::new(self.async_tx.clone()), self.wake.clone());
        Arc::new(move |local, remote| {
            let sent = tx.lock().unwrap_or_else(|e| e.into_inner()).send(Async::RemoteEdited(local, remote)).is_ok();
            if sent {
                wake();
            }
            sent
        })
    }

    /// Opens `files` with their default applications on a worker (items of a ZIP file are extracted first);
    /// errors show in the status bar.
    pub(super) fn open_files(&self, files: Vec<PathBuf>) {
        let (platform, send) = (self.platform, self.sender());
        // Files on a server open as local copies; saving one offers to upload it again.
        let notify = self.is_remote().then(|| self.remote_edit_notify());
        let _ = std::thread::Builder::new().name("open".into()).spawn(move || {
            let copies = match &notify {
                Some(notify) => files.iter().map(|f| crate::remote_files::open_path(f, Some(notify))).collect(),
                None => crate::archive::materialize(&files),
            };
            let files = match copies {
                Ok(files) => files,
                Err(e) => return send(Async::Error(filemar_core::tf!("common.cannot_extract_archive", e))),
            };
            let single = files.len() == 1;
            for path in files {
                // A shortcut to a folder opens the folder here, not in the system's file manager.
                if let Some(target) = platform.shortcut_target(&path).filter(|t| t.is_dir()) {
                    send(Async::OpenFolder(target, !single));
                    continue;
                }
                if let Err(e) = platform.open(&path, ParentWindow::default()) {
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    send(Async::Error(filemar_core::tf!("common.cannot_open", name, e)));
                }
            }
        });
    }

    // The grid of rows of the classic views (and of metro's board): hits, anchors, the drag's edge scrolling.

    pub(super) fn to_content(&self, p: V2) -> V2 {
        p - self.origin
    }

    /// The row of the list's grid under window point `p`, not on the scroll bar.
    pub(super) fn grid_row_at(&self, p: V2) -> Option<usize> {
        if !self.body.contains(p) || self.scroll.on_bar(p) {
            return None;
        }
        self.grid_hit(p)
    }

    /// The row of the list's grid at window point `p`.
    pub(super) fn grid_hit(&self, p: V2) -> Option<usize> {
        self.layout.hit(self.to_content(p), self.view.len())
    }

    /// Below the start of the cursor item in the list's grid, if it is in view.
    pub(super) fn cursor_anchor(&self) -> Option<gpui::Point<gpui::Pixels>> {
        let cursor = self.sel.cursor?;
        let row = super::selection::row_of(&self.view, cursor)?;
        let rect = self.layout.item_rect(row).translate(self.origin);
        let at = super::geom::v2(rect.left() + 24.0, rect.bottom());
        self.body.contains(at).then(|| at.to_point())
    }

    /// Window position of the grid's top left corner (with the details' header) in the last paint.
    pub(super) fn grid_origin(&self) -> (f32, f32) {
        let top = if self.mode() == ViewMode::Details { m::LIST_HEADER_HEIGHT } else { 0.0 };
        (self.body.left(), self.body.top() - top)
    }

    /// Scrolls the list while a drag is near its top or bottom edge, faster nearer the edge.
    pub(super) fn drag_scroll(&mut self, p: V2) {
        let now = Instant::now();
        let dt = self.drag_tick.map_or(0.0, |t| now.duration_since(t).as_secs_f32()).min(0.05);
        self.drag_tick = Some(now);
        let clip = self.body;
        let speed = |depth: f32| (1.0 - depth / DRAG_SCROLL_EDGE).clamp(0.2, 1.0) * m::AUTOSCROLL_SPEED * dt;
        let mut delta = V2::ZERO;
        if p.y < clip.top() + DRAG_SCROLL_EDGE {
            delta.y = speed(p.y - clip.top());
        } else if p.y > clip.bottom() - DRAG_SCROLL_EDGE {
            delta.y = -speed(clip.bottom() - p.y);
        }
        if delta != V2::ZERO {
            let before = self.scroll.offset;
            self.scroll.by(delta);
            self.origin = self.origin - (self.scroll.offset - before);
        }
    }
}

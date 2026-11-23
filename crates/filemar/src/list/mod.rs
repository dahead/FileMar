//! The file list of one tab: loading (streamed from a worker), sorting and hiding on index vectors, selection,
//! and the views (details, list, tiles, icons, and the drawn ones from the 3D landscape to the icicle), all
//! virtualized – only visible items are painted. The list paints itself on one canvas ([`canvas`]), so every view, the sticky
//! column header, the rubber band and the hover/press/focus states share one geometry ([`layout`]).
//! Navigation, reloading and the cache of recently shown folders are in [`nav`]; what the commands do with the
//! list is in [`actions`]; results of background work arrive in [`receive`].

mod actions;
pub mod budget;
mod canvas;
mod columns;
mod compare;
mod compare_select;
mod compare_view;
mod content;
mod details;
mod drag;
mod filtering;
mod folder_sizes;
pub mod format;
mod geom;
mod grid;
mod groups;
mod keys;
mod layout;
mod links;
mod loader;
mod look;
pub use look::FolderViewState;
mod fps;
mod media;
mod metro;
mod nav;
mod ops_api;
mod paint;
mod plat;
pub use paint::ERROR;
mod pointer;
pub mod prefetch;
mod receive;
mod rename;
mod scape;
mod scroll;
pub mod search;
mod search_live;
mod selection;
mod show;
mod space;
mod stamp;
mod summary;
mod tag_view;
mod tags;
mod text;
mod timeline;
mod trash;
mod unreachable;

// The list's API for the window code (status bar, drag & drop, clipboard, search box).
pub use compare::{CompareShow, FILTER_MARKS, color as mark_color};
pub use content::ListingStamp;
#[allow(unused_imports)]
pub use details::type_fallback;
#[allow(unused_imports)]
pub use drag::CutMark;
pub use filtering::FindState;
pub use search::Scope;
#[allow(unused_imports)]
pub use show::StatusText;

use crate::shared::Shared;
use crate::theme::Palette;
use filemar_core::folder_colors::Rgb;
use filemar_core::listing::Listing;
use filemar_core::listing::changes::NameIndex;
use filemar_core::listing::sort::{FolderPlacement, SortOrder};
use filemar_core::settings::ViewMode;
use filemar_core::undo::UndoEntry;
use filemar_platform::{DiskSpace, Location, Platform};
use futures::StreamExt as _;
use geom::V2;
use gpui::{Context, EventEmitter, FocusHandle, Pixels, Point, Task};
use layout::Layout;
use loader::{Loader, Wake};
use nav::Snapshot;
use receive::Async;
use selection::Selection;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, OnceLock};

/// Up to this many items the order is re-sorted with every streamed batch; larger folders show the batches in
/// arrival order and sort once at the end (a few ms instead of one sort per batch).
const SORT_EACH_BATCH: usize = 4096;

/// What the list tells its tab or window.
pub enum ListEvent {
    /// The list opened another folder by itself (double click, Backspace, Enter): record it in the history.
    Navigated { from: PathBuf, to: PathBuf },
    /// The list shows this folder (any reason).
    Shown(PathBuf),
    /// The list's look changed (view, zoom, sort order, grouping, columns): its tab keeps it.
    LookChanged,
    /// Right click (or the Menu key) at this window position: the window shows the item context menu.
    ContextMenu(Point<Pixels>),
    /// Right click on the column header at this window position: show [`FileList::column_menu_entries`].
    ColumnMenu(Point<Pixels>),
    /// Open this folder in a new tab (middle click, Ctrl+Enter).
    OpenInNewTab(PathBuf),
    /// These files were opened (recent files).
    Opened(Vec<PathBuf>),
    /// Something the user can undo happened (rename, new folder).
    Undo(UndoEntry),
    /// Opening this many files at once waits for confirmation: ask, then call
    /// [`FileList::open_selected_confirmed`].
    ConfirmOpen(usize),
    /// The shown server folder needs a login the user gives (a password, a host key to accept).
    NeedsLogin(PathBuf),
    /// The local copy of an opened server file was saved with changes: offer to upload it.
    RemoteEdited { local: PathBuf, remote: PathBuf },
    /// A search should show its results in a new tab of this folder (setting "Search results in a new tab").
    SearchInNewTab { scope: Scope, recursive: bool, query: String },
    /// Copy or move these files into `target` (the first-person view's inventory dropped); `read_only`: some come
    /// from a folder they cannot be moved out of (an archive).
    Transfer { kind: filemar_core::file_ops::OpKind, paths: Vec<PathBuf>, read_only: bool, target: PathBuf },
    /// Move these files to the trash (the platformer view threw them away); `ask`: first ask, telling how many files
    /// and bytes they are.
    Trash { paths: Vec<PathBuf>, ask: Option<filemar_core::plat::discard::Measured> },
    /// Alt was held for something in the list (the timeline's spotlight): released, it is no Alt alone that gives
    /// the menu bar the keyboard.
    AltUsed,
}

impl EventEmitter<ListEvent> for FileList {}

pub struct FileList {
    platform: &'static dyn Platform,
    folder: PathBuf,
    mode: ViewMode,
    /// The shown folder's items; shared so a worker can read it without a copy (comparing the two lists). Change it
    /// only through `listing_mut` / `set_listing` (`content.rs`), which keep the versions below.
    listing: Arc<Listing>,
    /// Bumped whenever the items change (in place or replaced).
    content_version: u64,
    /// Bumped whenever item indices stop meaning the same items (a listing with other names replaced it).
    index_epoch: u64,
    /// All items, sorted.
    order: Vec<u32>,
    /// Display names by item name in This PC ("Data (/dev/sda1)" for `/mnt/data`), from its last read.
    labels: Vec<(String, String)>,
    /// In the trash: each item's id, original place and real path, by item index (from its last read).
    trash: Vec<filemar_platform::TrashEntry>,
    /// In a tag view or a compare view: each item's real path, by item index (from its last read).
    tagged: Vec<PathBuf>,
    /// The result a compare view shows (`compare_view.rs`).
    compared: compare_view::Compared,
    /// Shown items in order (hidden and filtered items removed; grouped in details with "Group by").
    view: Vec<u32>,
    /// "Group by" (the folder's look) and the groups of the view with their first rows.
    group_by: filemar_core::listing::group::GroupBy,
    groups: Vec<filemar_core::listing::group::GroupHead>,
    group_rows: Arc<[u32]>,
    /// The view was grouped when it was built (follows view changes).
    grouped: bool,
    sel: Selection,
    sort: SortOrder,
    /// Folders before or after the files (the setting, the same for every list).
    folders: FolderPlacement,
    /// Zoom and columns of the shown folder's look (`look.rs`).
    look: look::LookState,
    show_hidden: bool,
    loader: Option<Loader>,
    /// The running load replaces the shown items only when complete (refresh, cached folder): no flicker.
    reloading: bool,
    /// The folder changed while the list could not merge it: reload when it is shown.
    stale: bool,
    error: Option<String>,
    /// Message for the status bar (e.g. a file that could not be opened) and whether it is an error.
    message: Option<(String, bool)>,
    sized: folder_sizes::SizedDirs,
    /// Dimensions and durations read for the painted rows.
    media: media::MediaView,
    /// After a reload: select these names again (refresh keeps the selection, rename selects the new name).
    reselect: Option<Vec<String>>,
    /// Start renaming the reselected item (a new folder or file).
    rename_after_reselect: bool,
    colors: FolderColorMap,
    locations: Arc<OnceLock<Vec<Location>>>,
    net: crate::network::NetHandle,
    /// Whether the folder shows the Status column, and the cloud folders' version that was decided with.
    cloud: Option<(bool, u64)>,
    /// Marks of "Compare the two lists" (`compare.rs`).
    compare: compare::Marks,
    /// Tags of the shown items (`tags.rs`).
    tags: tags::ItemTags,
    /// Bumped whenever the shown items change (sorting, filtering, new items).
    view_version: u64,
    /// Totals of the selection and the compare marks, counted once per change.
    summaries: summary::Summaries,
    disk: Option<DiskSpace>,
    /// Name → item index for applying watcher changes; reset whenever the listing is replaced.
    names: NameIndex,
    /// Items deleted since the listing was read (they stay in the arena until the next full read).
    removed: usize,
    /// Recently shown folders of this list, newest last (back/forward and up show them at once).
    cache: VecDeque<Snapshot>,
    /// The listing was dropped for the memory budget (`budget.rs`); read again when shown.
    unloaded: Option<budget::Unloaded>,
    /// Last paint: when the list was last on screen (the memory budget drops the oldest first).
    shown_at: std::time::Instant,
    /// Geometry of the last paint, for keyboard navigation and the rename field.
    layout: Layout,
    /// Window position of the content origin (scrolled) in the last paint.
    origin: V2,
    /// The list's body in window coordinates (below the header in the details view) in the last paint.
    body: geom::Rect,
    scroll: scroll::ScrollState,
    /// The keyboard was used last: show the focus ring on the cursor item.
    keyboard_focus: bool,
    /// The other half of the shown split view: its selection is drawn in the inactive (gray) color.
    inactive: bool,
    pointer: pointer::PointerState,
    /// Row of the folder item a drag is over (drawn as the drop target).
    drop_row: Option<usize>,
    /// Folder a drop would go to (found while the drag moves over the list).
    drop_folder: Option<PathBuf>,
    /// The GPUI drag of this list's selection (`crate::drop`).
    file_drag: crate::drop::FileDrag,
    /// Time of the last edge-scroll step of a drag over the list.
    drag_tick: Option<std::time::Instant>,
    cut: drag::CutItems,
    unreachable: unreachable::Unreachable,
    header: columns::HeaderState,
    type_ahead: keys::TypeAhead,
    rename: Option<rename::Rename>,
    /// The 3D landscape view's scene and camera.
    scape: scape::Scape,
    /// The timeline view's lane and scale.
    timeline: timeline::Timeline,
    /// The metro map view's map and camera.
    metro: metro::Metro,
    /// The first-person view's room, player and overlays.
    fps: fps::Fps,
    /// The platformer view's level, character and overlays.
    plat: plat::Plat,
    /// The space views' size tree, focus and bars.
    space: space::Space,
    async_tx: Sender<Async>,
    async_rx: Receiver<Async>,
    /// Bumped whenever other items are shown (navigation, reload).
    load_generation: u64,
    /// Generation of the icon requests for the shown items (see `Icons::new_folder`) and the load generation it is
    /// for.
    icon_generation: (u64, u64),
    find: FindState,
    find_timer: Option<Task<()>>,
    /// Search results shown instead of the folder's items.
    search: Option<search::Results>,
    focus: FocusHandle,
    /// Called by worker threads; wakes the foreground task that takes their results.
    wake: Wake,
    _pump: Task<()>,
    /// The palette of the last render.
    palette: &'static Palette,
    /// Scratch buffer for formatting cells.
    buf: String,
}

/// Folder colors of the shown folder's subfolders: the inherited color plus colors set on single subfolders; and
/// the subfolders that are places with their own icon (drives in This PC, Documents in the home folder).
#[derive(Default)]
struct FolderColorMap {
    inherited: Option<Rgb>,
    items: HashMap<u32, Rgb>,
    /// [`filemar_core::folder_colors::FolderColors::version`] these colors were taken from.
    version: u64,
    places: HashMap<u32, filemar_platform::PlaceIcon>,
    /// The version of [`Shared::places`] the places were taken from.
    places_version: u64,
}

impl FileList {
    pub fn new(
        platform: &'static dyn Platform,
        settings: &filemar_core::settings::Settings,
        cx: &mut Context<Self>,
    ) -> Self {
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<()>();
        let wake: Wake = Arc::new(move || {
            let _ = tx.unbounded_send(());
        });
        // One foreground task takes the results of all workers whenever one signals; wake-ups that piled up merge.
        let pump = cx.spawn(async move |this, cx| {
            while rx.next().await.is_some() {
                while rx.try_recv().is_ok() {}
                if this.update(cx, |list, cx| list.receive(cx)).is_err() {
                    break;
                }
            }
        });
        // Settings changed elsewhere (menu, other windows): sort order, hidden items, columns, zoom.
        cx.observe_global::<Shared>(|list, cx| {
            list.sync_settings(cx);
            cx.notify();
        })
        .detach();
        budget::register(cx.entity().downgrade(), cx);
        let id = cx.entity_id();
        cx.on_release(move |list: &mut FileList, cx| {
            if list.icon_generation.0 != 0 && cx.has_global::<crate::icons::Icons>() {
                cx.global_mut::<crate::icons::Icons>().release(list.icon_generation.0);
            }
            crate::watch::FolderWatch::forget(id, cx);
        })
        .detach();
        let (async_tx, async_rx) = channel();
        let defaults = settings.default_look();
        FileList {
            platform,
            folder: PathBuf::new(),
            mode: defaults.view,
            listing: Arc::default(),
            content_version: 0,
            index_epoch: 0,
            order: Vec::new(),
            labels: Vec::new(),
            trash: Vec::new(),
            tagged: Vec::new(),
            compared: Default::default(),
            view: Vec::new(),
            sel: Selection::default(),
            sort: defaults.sort,
            folders: settings.folder_placement,
            group_by: defaults.group_by,
            look: look::LookState::new(defaults),
            show_hidden: settings.show_hidden,
            groups: Vec::new(),
            group_rows: Arc::from(Vec::new()),
            grouped: false,
            loader: None,
            reloading: false,
            stale: false,
            error: None,
            message: None,
            sized: Default::default(),
            media: Default::default(),
            reselect: None,
            rename_after_reselect: false,
            colors: FolderColorMap::default(),
            locations: Shared::get(cx).locations.clone(),
            net: Shared::get(cx).network.handle(),
            cloud: None,
            compare: compare::Marks::default(),
            tags: tags::ItemTags::default(),
            view_version: 0,
            summaries: Default::default(),
            disk: None,
            names: NameIndex::default(),
            removed: 0,
            cache: VecDeque::new(),
            unloaded: None,
            shown_at: std::time::Instant::now(),
            layout: Layout::details(0.0, crate::theme::metrics::ICON_SMALL, Arc::from(Vec::new())),
            origin: V2::ZERO,
            body: geom::Rect::default(),
            scroll: Default::default(),
            keyboard_focus: false,
            inactive: false,
            pointer: Default::default(),
            drop_row: None,
            drop_folder: None,
            file_drag: crate::drop::FileDrag::new(),
            drag_tick: None,
            cut: Default::default(),
            unreachable: Default::default(),
            header: Default::default(),
            type_ahead: Default::default(),
            rename: None,
            scape: Default::default(),
            timeline: Default::default(),
            metro: Default::default(),
            fps: Default::default(),
            plat: Default::default(),
            space: Default::default(),
            async_tx,
            async_rx,
            load_generation: 0,
            icon_generation: (0, u64::MAX),
            find: FindState::new(settings),
            find_timer: None,
            search: None,
            focus: cx.focus_handle(),
            wake,
            _pump: pump,
            palette: crate::theme::palettes::light(),
            buf: String::new(),
        }
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The name shown for `item`: a drive's label in This PC, else its name.
    pub fn display_name(&self, item: usize) -> &str {
        let name = self.listing.name(item);
        if self.labels.is_empty() || !filemar_core::virtual_folder::is_this_pc(&self.folder) {
            return name;
        }
        self.labels.iter().find(|(n, _)| n == name).map_or(name, |(_, label)| label)
    }

    pub fn mode(&self) -> ViewMode {
        self.mode
    }

    /// The items are being read, or will be when the list is shown (dropped for the memory budget).
    pub fn is_loading(&self) -> bool {
        self.loader.is_some() || self.unloaded.is_some()
    }

    /// Follows settings changed elsewhere (menu, other windows): hidden items, folder placement, the folder's look,
    /// folder colors.
    fn sync_settings(&mut self, cx: &mut Context<Self>) {
        self.sync_look(cx);
        let s = &Shared::get(cx).settings;
        if self.show_hidden != s.show_hidden {
            self.show_hidden = s.show_hidden;
            self.rebuild_view();
        }
        if self.folders != s.folder_placement {
            self.folders = s.folder_placement;
            self.resort();
        }
        // A folder was colored (here, in the navigation pane, a tab or another window): its subfolders shown here
        // take the color at once.
        if s.folder_colors.version() != self.colors.version || Shared::get(cx).places().1 != self.colors.places_version
        {
            self.update_colors(cx);
        }
        self.sync_tag_list(cx);
    }

    /// The list's sort order.
    pub fn sort(&self) -> SortOrder {
        self.sort
    }

    /// Sorts the list by `sort` for this list only ([`Self::sort_by_user`] remembers it for the folder).
    pub fn set_sort(&mut self, sort: SortOrder, cx: &mut Context<Self>) {
        if self.sort != sort {
            self.sort = sort;
            self.resort();
            cx.notify();
        }
    }

    pub(super) fn resort(&mut self) {
        let ranks = match self.sort.key {
            filemar_core::listing::sort::SortKey::Tags => self.tag_ranks(),
            _ => self.compare_ranks(),
        };
        let (sort, folders) = (self.sort, self.folders);
        filemar_core::listing::sort::sort_indices_ranked(&self.listing, &mut self.order, sort, folders, &ranks);
        self.rebuild_view();
    }

    pub(super) fn rebuild_view(&mut self) {
        self.view_version += 1;
        self.view.clear();
        let filter = self.compiled_filter();
        // The landscape keeps subfolders with matches below them (their search beams).
        let deep = if filter.is_some() { self.scape_deep_matches() } else { HashSet::new() };
        let (listing, show_hidden) = (&self.listing, self.show_hidden);
        let visible = |&i: &u32| show_hidden || !listing.item(i as usize).is_hidden();
        let kept = |i: usize| !deep.is_empty() && listing.item(i).is_dir() && deep.contains(listing.name(i));
        match &filter {
            None if show_hidden => self.view.extend_from_slice(&self.order),
            None => self.view.extend(self.order.iter().copied().filter(visible)),
            Some(f) => self.view.extend(
                self.order
                    .iter()
                    .copied()
                    .filter(|&i| visible(&i) && (f.matches(listing, i as usize) || kept(i as usize))),
            ),
        }
        self.apply_compare_filter();
        self.apply_tag_filter();
        self.apply_groups();
        self.sel.keep_only(&self.view);
    }

    /// Selects these names once the running reload is done (new items from extract or compress).
    pub fn reselect_names(&mut self, names: Vec<String>) {
        if !names.is_empty() {
            self.reselect = Some(names);
        }
    }

    fn apply_reselect(&mut self, cx: &mut Context<Self>) {
        let Some(names) = self.reselect.take() else { return };
        let rename = std::mem::take(&mut self.rename_after_reselect);
        if names.is_empty() {
            return;
        }
        self.sel.clear();
        let by_name: HashMap<&str, u32> = self.view.iter().map(|&i| (self.listing.name(i as usize), i)).collect();
        let mut first = None;
        for name in &names {
            if let Some(&item) = by_name.get(name.as_str()) {
                self.sel.set(item, true);
                first.get_or_insert(item);
            }
        }
        self.sel.cursor = first;
        self.sel.anchor = first;
        self.scroll.to_item = first;
        if rename && first.is_some() {
            self.begin_rename(cx);
        }
    }

    fn update_colors(&mut self, cx: &Context<Self>) {
        let shared = Shared::get(cx);
        let colors = &shared.settings.folder_colors;
        let (places, places_version) = shared.places();
        self.colors = FolderColorMap { version: colors.version(), places_version, ..FolderColorMap::default() };
        // Colors and place icons are those of the shown folder's subfolders: search hits come from anywhere below.
        if self.search.is_some() {
            return;
        }
        let here = places.children(&self.folder);
        if !here.is_empty() {
            let case = self.platform.path_case();
            for i in 0..self.listing.len() {
                let name = self.listing.os_name(i);
                if self.listing.item(i).is_dir()
                    && let Some((_, place)) = here.iter().find(|(n, _)| case.os_eq(n, name))
                {
                    self.colors.places.insert(i as u32, *place);
                }
            }
        }
        if colors.is_empty() {
            return;
        }
        self.colors.inherited = colors.inherited(&self.folder);
        let children = colors.children_of(&self.folder);
        if children.is_empty() {
            return;
        }
        let case = colors.case();
        for i in 0..self.listing.len() {
            if !self.listing.item(i).is_dir() {
                continue;
            }
            let key = case.key(self.listing.name(i));
            if let Some((_, color)) = children.iter().find(|(name, _)| *name == key) {
                self.colors.items.insert(i as u32, *color);
            }
        }
    }

    /// The place an item is (drive in This PC, Documents in the home folder), which picks its icon.
    fn place(&self, item: u32) -> Option<filemar_platform::PlaceIcon> {
        self.colors.places.get(&item).copied()
    }

    fn folder_color(&self, item: u32) -> Option<Rgb> {
        self.colors.items.get(&item).copied().or(self.colors.inherited)
    }

    /// Whether the folder lies in a cloud folder with sync attributes (Cloud Files API): the status column is shown
    /// there (not in a Nextcloud folder on Linux, whose files carry no sync state).
    fn is_cloud(&mut self) -> bool {
        // The monitor's cloud folders once it has looked (sync clients set up later included), else the ones read
        // at start.
        let net = self.net.snapshot();
        let version = if net.ready { net.cloud_version } else { 0 };
        if let Some((cloud, v)) = self.cloud
            && v == version
        {
            return cloud;
        }
        let Some(locations) = (if net.ready { Some(&net.cloud) } else { self.locations.get() }) else { return false };
        let case = self.platform.path_case();
        let cloud = locations.iter().any(|l| l.sync_state && case.is_under(&self.folder, &l.path));
        self.cloud = Some((cloud, version));
        cloud
    }
}

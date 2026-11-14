//! The file list of one tab: loading (streamed from a worker), sorting and hiding on index vectors, selection,
//! and the five views (details, list, tiles, medium and large icons), all virtualized – only visible items are
//! painted. The list paints itself on one canvas ([`canvas`]), so every view, the sticky
//! column header, the rubber band and the hover/press/focus states share one geometry ([`layout`]).
//! Navigation, reloading and the cache of recently shown folders are in [`nav`]; what the commands do with the
//! list is in [`actions`]; results of background work arrive in [`receive`].

mod actions;
pub mod budget;
mod canvas;
mod column_menu;
mod columns;
mod custom;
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
pub mod level;
mod links;
mod loader;
mod loader_vfs;
mod nav;
mod node_ops;
mod node_order;
mod ops_api;
mod paint;
pub use paint::ERROR;
mod plugin_folder;
mod plugin_info;
mod plugin_order;
mod plugin_tab;
mod plugin_view;
mod pointer;
mod receive;
mod rename;
mod scroll;
pub mod search;
mod search_live;
pub mod select_paths;
pub mod selection;
mod show;
mod stamp;
mod summary;
mod text;
mod trash;
mod unreachable;
pub mod vfs_changes;
mod vfs_message;

// The list's API for the window code (status bar, drag & drop, clipboard, search box).
#[allow(unused_imports)]
pub use details::type_fallback;
#[allow(unused_imports)]
pub use drag::CutMark;
pub use filtering::FindState;
pub use plugin_info::{Budget, MAX_REPLY_TEXT, TooLarge, path_text};
pub use search::Scope;
#[allow(unused_imports)]
pub use show::StatusText;
#[allow(unused_imports)]
pub use vfs_message::BenchLevel;

use crate::shared::Shared;
use crate::theme::Palette;
use filemar_core::folder_colors::Rgb;
use filemar_core::listing::Listing;
use filemar_core::listing::changes::NameIndex;
use filemar_core::listing::sort::SortOrder;
use filemar_core::settings::ViewMode;
use filemar_core::undo::UndoEntry;
use filemar_platform::{DiskSpace, Location, LocationGroup, Platform};
use futures::StreamExt as _;
use geom::V2;
use gpui::{Context, EventEmitter, FocusHandle, Pixels, Point, Task};
use layout::Layout;
use loader::{Loader, Wake};
use nav::Snapshot;
use receive::Async;
use selection::Selection;
use std::collections::{HashMap, VecDeque};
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
    /// Run this plugin command (filemar's key) on the list (the button of a plugin's message).
    PluginCommand(String),
    /// Opening this many files at once waits for confirmation: ask, then call
    /// [`FileList::open_selected_confirmed`].
    ConfirmOpen(usize),
    /// Open this node of a plugin, whose contents can be read, in a tab of its own.
    OpenNode(PathBuf),
}

impl EventEmitter<ListEvent> for FileList {}

pub struct FileList {
    platform: &'static dyn Platform,
    folder: PathBuf,
    mode: ViewMode,
    listing: Listing,
    /// All items, sorted.
    order: Vec<u32>,
    /// Display names by item name in This PC ("Data (/dev/sda1)" for `/mnt/data`), from its last read.
    labels: Vec<(String, String)>,
    /// In the trash: each item's id, original place and real path, by item index (from its last read).
    trash: Vec<filemar_platform::TrashEntry>,
    /// In a plugin's virtual folder: its entries by item index and what the plugin said about it.
    level: level::Level,
    /// The shown level of a virtual file system is held while the list shows it (its plugin hears when not).
    hold: Option<crate::plugins::vfs::Hold>,
    /// A plugin's virtual folder: what a running read listed, the selection to restore, the folders shown.
    vfolder: plugin_folder::PluginFolderState,
    /// A plugin's nodes: the node to select once shown, the query its plugin searched for.
    nodes: node_ops::NodeOpsState,
    /// Sorted by this plugin column (settings key) while it exists; `sort` gives the direction.
    plugin_sort: Option<String>,
    /// "Group by" a plugin column (from the settings).
    group_by_plugin: String,
    /// Shown items in order (hidden and filtered items removed; grouped in details with "Group by").
    view: Vec<u32>,
    /// "Group by" (from the settings) and the groups of the view with their first rows.
    group_by: filemar_core::listing::group::GroupBy,
    /// A plugin set this list's grouping (`TAB_SET_GROUP_BY`): the settings' grouping does not apply to it.
    group_override: bool,
    groups: Vec<filemar_core::listing::group::GroupHead>,
    group_rows: Arc<[u32]>,
    /// The view was grouped when it was built (follows view changes).
    grouped: bool,
    sel: Selection,
    sort: SortOrder,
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
    /// After a reload: select these names again (refresh keeps the selection, rename selects the new name).
    reselect: Option<Vec<String>>,
    /// Start renaming the reselected item (a new folder or file).
    rename_after_reselect: bool,
    /// Plugins' selections waiting for the running load.
    pending_selects: Vec<select_paths::PendingSelect>,
    colors: FolderColorMap,
    locations: Arc<OnceLock<Vec<Location>>>,
    cloud: Option<bool>,
    /// What plugins show for the shown folder (marks, status texts, drive icons).
    plugins: plugin_view::PluginView,
    /// Bumped whenever the shown items change (the selection's totals follow it).
    view_version: u64,
    /// Totals of the selection, counted once per change.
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

/// Folder colors of the shown folder's subfolders: the inherited color plus colors set on single subfolders.
#[derive(Default)]
struct FolderColorMap {
    inherited: Option<Rgb>,
    items: HashMap<u32, Rgb>,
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
        FileList {
            platform,
            folder: PathBuf::new(),
            mode: settings.default_view,
            listing: Listing::default(),
            order: Vec::new(),
            labels: Vec::new(),
            trash: Vec::new(),
            level: level::Level::default(),
            hold: None,
            vfolder: Default::default(),
            nodes: Default::default(),
            plugin_sort: None,
            group_by_plugin: settings.group_by_plugin.clone(),
            view: Vec::new(),
            sel: Selection::default(),
            sort: settings.sort,
            show_hidden: settings.show_hidden,
            group_by: settings.group_by,
            group_override: false,
            groups: Vec::new(),
            group_rows: Arc::from(Vec::new()),
            grouped: false,
            loader: None,
            reloading: false,
            stale: false,
            error: None,
            message: None,
            sized: Default::default(),
            reselect: None,
            rename_after_reselect: false,
            pending_selects: Vec::new(),
            colors: FolderColorMap::default(),
            locations: Shared::get(cx).locations.clone(),
            cloud: None,
            plugins: Default::default(),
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
            async_tx,
            async_rx,
            load_generation: 0,
            icon_generation: (0, u64::MAX),
            find: FindState::default(),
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

    /// Follows settings changed elsewhere (menu, other windows): hidden items and the grouping (unless a plugin set
    /// the list's own). The sort order is the list's own (per tab, like FileMan); the settings only hold the order
    /// new tabs start with.
    fn sync_settings(&mut self, cx: &mut Context<Self>) {
        let s = &Shared::get(cx).settings;
        let group_by = if self.group_override { self.group_by } else { s.group_by };
        let show_hidden = s.show_hidden;
        if !self.group_override && self.group_by_plugin != s.group_by_plugin {
            self.group_by_plugin.clone_from(&s.group_by_plugin);
            self.plugins.order.dirty = true;
        }
        if self.show_hidden != show_hidden || self.group_by != group_by {
            self.show_hidden = show_hidden;
            self.group_by = group_by;
            self.rebuild_view();
        }
    }

    /// The list's sort order.
    pub fn sort(&self) -> SortOrder {
        self.sort
    }

    /// Sorts the list by `sort` (a restored tab's order, or a sort command).
    pub fn set_sort(&mut self, sort: SortOrder, cx: &mut Context<Self>) {
        if self.sort != sort {
            self.sort = sort;
            self.resort();
            cx.notify();
        }
    }

    fn resort(&mut self) {
        if !self.sort_by_plugin() && !self.sort_by_node_type() {
            filemar_core::listing::sort::sort_indices(&self.listing, &mut self.order, self.sort);
        }
        self.rebuild_view();
    }

    pub(super) fn rebuild_view(&mut self) {
        self.view_version += 1;
        self.view.clear();
        let filter = self.compiled_filter();
        let (listing, show_hidden) = (&self.listing, self.show_hidden);
        let visible = |&i: &u32| show_hidden || !listing.item(i as usize).is_hidden();
        match &filter {
            None if show_hidden => self.view.extend_from_slice(&self.order),
            None => self.view.extend(self.order.iter().copied().filter(visible)),
            Some(f) => {
                self.view.extend(self.order.iter().copied().filter(|i| visible(i) && f.matches(listing, *i as usize)))
            }
        }
        self.apply_plugin_filters();
        self.apply_groups();
        self.sel.keep_only(&self.view);
    }

    /// Selects these names once the running reload is done (new items from extract or compress).
    pub fn reselect_names(&mut self, names: Vec<String>) {
        if names.is_empty() {
            return;
        }
        // Entries of a virtual file system are named by their addresses (names are ambiguous there).
        let is_address = |n: &String| filemar_core::virtual_folder::vfs_level(std::path::Path::new(n)).is_some();
        if self.in_vfs_level() && names.iter().all(is_address) {
            self.vfolder.reselect = Some(names);
            if self.loader.is_none() {
                self.apply_plugin_reselect();
            }
            return;
        }
        self.reselect = Some(names);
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
        let colors = &Shared::get(cx).settings.folder_colors;
        self.colors = FolderColorMap::default();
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

    fn folder_color(&self, item: u32) -> Option<Rgb> {
        self.colors.items.get(&item).copied().or(self.colors.inherited)
    }

    /// Whether the folder lies in a cloud folder (OneDrive): the status column is shown there.
    fn is_cloud(&mut self) -> bool {
        if let Some(cloud) = self.cloud {
            return cloud;
        }
        let Some(locations) = self.locations.get() else { return false };
        let case = self.platform.path_case();
        let cloud = locations.iter().any(|l| l.group == LocationGroup::Cloud && case.is_under(&self.folder, &l.path));
        self.cloud = Some(cloud);
        cloud
    }

    /// Number of shown items and the first `n` of them (name, is folder) in display order, for the tab preview.
    pub fn preview_items(&self, n: usize) -> (usize, impl Iterator<Item = (&str, bool)>) {
        let items =
            self.view.iter().take(n).map(|&i| (self.listing.name(i as usize), self.listing.item(i as usize).is_dir()));
        (self.view.len(), items)
    }
}

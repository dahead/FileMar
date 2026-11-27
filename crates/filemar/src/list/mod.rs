//! The file list of one tab: loading (streamed from a worker), sorting and hiding on index vectors, selection,
//! and the views (details, list, tiles, icons, and the drawn ones from the 3D landscape to the icicle), all
//! virtualized – only visible items are painted. The list paints itself on one canvas ([`canvas`]), so every view, the sticky
//! column header, the rubber band and the hover/press/focus states share one geometry ([`layout`]).
//! Navigation, reloading and the cache of recently shown folders are in [`nav`]; what the commands do with the
//! list is in [`actions`]; results of background work arrive in [`receive`].

mod actions;
pub mod budget;
mod calendar;
mod canvas;
mod colors;
mod columns;
mod compare;
mod compare_select;
mod compare_view;
mod content;
mod core;
mod deep;
mod details;
mod drag;
mod events;
pub use events::ListEvent;
mod filtering;
mod folder_sizes;
pub mod format;
mod geom;
mod grid;
mod groups;
mod keys;
mod layout;
mod library;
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
mod saved_view;
mod scan_job;
mod scape;
mod scroll;
pub mod search;
mod search_live;
mod search_worker;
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
mod view;
mod view_states;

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
use filemar_core::listing::changes::NameIndex;
use filemar_core::listing::sort::{FolderPlacement, SortOrder};
use filemar_core::settings::ViewMode;
use filemar_platform::{DiskSpace, Location, Platform};
use futures::StreamExt as _;
use geom::V2;
use gpui::{Context, FocusHandle, Task};
use layout::Layout;
use loader::{Loader, Wake};
use nav::Snapshot;
use receive::Async;
use selection::Selection;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, OnceLock};

/// Up to this many items the order is re-sorted with every streamed batch; larger folders show the batches in
/// arrival order and sort once at the end (a few ms instead of one sort per batch).
const SORT_EACH_BATCH: usize = 4096;

pub struct FileList {
    /// What the views read and change (`core.rs`).
    core: core::ListCore,
    /// The views left since the last paint, one bit each (`view.rs`).
    left: u16,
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
    /// "Group by" (the folder's look) and the groups of the view with their first rows.
    group_by: filemar_core::listing::group::GroupBy,
    groups: Vec<filemar_core::listing::group::GroupHead>,
    /// Grouped by type: the group of each extension id and what it was made from (see `groups::type_groups_stale`).
    type_groups: groups::TypeGroups,
    group_rows: Arc<[u32]>,
    /// The view was grouped when it was built (follows view changes).
    grouped: bool,
    /// Folders before or after the files (the setting, the same for every list).
    folders: FolderPlacement,
    /// Zoom and columns of the shown folder's look (`look.rs`).
    look: look::LookState,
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
    colors: colors::FolderColorMap,
    locations: Arc<OnceLock<Vec<Location>>>,
    net: crate::network::NetHandle,
    /// Whether the folder shows the Status column, and the cloud folders' version that was decided with.
    cloud: Option<(bool, u64)>,
    /// Marks of "Compare the two lists" (`compare.rs`).
    compare: compare::Marks,
    /// Tags of the shown items (`tags.rs`).
    tags: tags::ItemTags,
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
    /// Folder a drop would go to (found while the drag moves over the list).
    drop_folder: Option<PathBuf>,
    /// The GPUI drag of this list's selection (`crate::drop`).
    file_drag: crate::drop::FileDrag,
    cut: drag::CutItems,
    unreachable: unreachable::Unreachable,
    type_ahead: keys::TypeAhead,
    rename: Option<rename::Rename>,
    /// The drawn views' states, made on first use.
    views: view_states::ViewStates,
    async_rx: Receiver<Async>,
    find: FindState,
    find_timer: Option<Task<()>>,
    /// Search results shown instead of the folder's items.
    search: Option<search::Results>,
    /// The search box's scope and subfolders button from before a saved search's view, which only filters (they
    /// come back when the tab leaves the view).
    saved_scope: Option<(Scope, bool)>,
    _pump: Task<()>,
    /// Scratch buffer for formatting cells.
    buf: String,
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
            if list.core.icon_generation.id != 0 && cx.has_global::<crate::icons::Icons>() {
                cx.global_mut::<crate::icons::Icons>().release(list.core.icon_generation.id);
            }
            crate::watch::FolderWatch::forget(id, cx);
        })
        .detach();
        let (async_tx, async_rx) = channel();
        let defaults = settings.default_look();
        FileList {
            core: core::ListCore {
                platform,
                folder: PathBuf::new(),
                mode: defaults.view,
                listing: Arc::default(),
                content_version: 0,
                index_epoch: 0,
                view: Vec::new(),
                sel: Selection::default(),
                deep: Default::default(),
                sort: defaults.sort,
                show_hidden: settings.show_hidden,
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
                icon_generation: content::IconGeneration::NONE,
                focus: cx.focus_handle(),
                wake,
                palette: crate::theme::palettes::light(),
            },
            left: 0,
            order: Vec::new(),
            labels: Vec::new(),
            trash: Vec::new(),
            tagged: Vec::new(),
            compared: Default::default(),
            folders: settings.folder_placement,
            group_by: defaults.group_by,
            look: look::LookState::new(defaults),
            groups: Vec::new(),
            type_groups: Default::default(),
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
            colors: Default::default(),
            locations: Shared::get(cx).locations.clone(),
            net: Shared::get(cx).network.handle(),
            cloud: None,
            compare: compare::Marks::default(),
            tags: tags::ItemTags::default(),
            summaries: Default::default(),
            disk: None,
            names: NameIndex::default(),
            removed: 0,
            cache: VecDeque::new(),
            unloaded: None,
            shown_at: std::time::Instant::now(),
            drop_folder: None,
            file_drag: crate::drop::FileDrag::new(),
            cut: Default::default(),
            unreachable: Default::default(),
            type_ahead: Default::default(),
            rename: None,
            views: Default::default(),
            async_rx,
            find: FindState::new(settings),
            find_timer: None,
            search: None,
            saved_scope: None,
            _pump: pump,
            buf: String::new(),
        }
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.core.focus
    }

    pub fn folder(&self) -> &Path {
        &self.core.folder
    }

    /// The name shown for `item`: a drive's label in This PC, else its name.
    pub fn display_name(&self, item: usize) -> &str {
        let name = self.core.listing.name(item);
        if self.labels.is_empty() || !filemar_core::virtual_folder::is_this_pc(&self.core.folder) {
            return name;
        }
        self.labels.iter().find(|(n, _)| n == name).map_or(name, |(_, label)| label)
    }

    pub fn mode(&self) -> ViewMode {
        self.core.mode
    }

    /// The items are being read, or will be when the list is shown (dropped for the memory budget).
    pub fn is_loading(&self) -> bool {
        self.loader.is_some() || self.unloaded.is_some() || (self.in_saved_search() && self.is_search_running())
    }

    /// Follows settings changed elsewhere (menu, other windows): hidden items, folder placement, the folder's look,
    /// folder colors.
    fn sync_settings(&mut self, cx: &mut Context<Self>) {
        self.sync_look(cx);
        let s = &Shared::get(cx).settings;
        if self.core.show_hidden != s.show_hidden {
            self.core.show_hidden = s.show_hidden;
            self.rebuild_view();
        }
        if self.folders != s.folder_placement {
            self.folders = s.folder_placement;
            self.resort();
        }
        // A folder was colored (here, in the navigation pane, a tab or another window): its subfolders shown here
        // take the color at once.
        if self.colors_outdated(cx) {
            self.update_colors(cx);
        }
        self.sync_tag_list(cx);
        self.sync_saved_search(cx);
    }

    /// The list's sort order.
    pub fn sort(&self) -> SortOrder {
        self.core.sort
    }

    /// Sorts the list by `sort` for this list only ([`Self::sort_by_user`] remembers it for the folder).
    pub fn set_sort(&mut self, sort: SortOrder, cx: &mut Context<Self>) {
        if self.core.sort != sort {
            self.core.sort = sort;
            self.resort();
            cx.notify();
        }
    }

    pub(super) fn resort(&mut self) {
        let ranks = match self.core.sort.key {
            filemar_core::listing::sort::SortKey::Tags => self.tag_ranks(),
            _ => self.compare_ranks(),
        };
        let (sort, folders) = (self.core.sort, self.folders);
        filemar_core::listing::sort::sort_indices_ranked(&self.core.listing, &mut self.order, sort, folders, &ranks);
        self.rebuild_view();
    }

    pub(super) fn rebuild_view(&mut self) {
        self.core.view_version += 1;
        self.core.view.clear();
        let filter = self.compiled_filter();
        // The landscape keeps subfolders with matches below them (their search beams).
        let deep = if filter.is_some() { self.scape_deep_matches() } else { HashSet::new() };
        let (listing, show_hidden) = (&self.core.listing, self.core.show_hidden || self.saved_shows_hidden());
        let visible = |&i: &u32| show_hidden || !listing.item(i as usize).is_hidden();
        let kept = |i: usize| !deep.is_empty() && listing.item(i).is_dir() && deep.contains(listing.name(i));
        match &filter {
            None if show_hidden => self.core.view.extend_from_slice(&self.order),
            None => self.core.view.extend(self.order.iter().copied().filter(visible)),
            Some(f) => self.core.view.extend(
                self.order
                    .iter()
                    .copied()
                    .filter(|&i| visible(&i) && (f.matches(listing, i as usize) || kept(i as usize))),
            ),
        }
        self.apply_compare_filter();
        self.apply_tag_filter();
        self.apply_groups();
        self.core.sel.keep_only(&self.core.view);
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
        self.core.sel.clear();
        let by_name: HashMap<&str, u32> =
            self.core.view.iter().map(|&i| (self.core.listing.name(i as usize), i)).collect();
        let mut first = None;
        for name in &names {
            if let Some(&item) = by_name.get(name.as_str()) {
                self.core.sel.set(item, true);
                first.get_or_insert(item);
            }
        }
        self.core.sel.cursor = first;
        self.core.sel.anchor = first;
        self.core.scroll.to_item = first;
        if rename && first.is_some() {
            self.begin_rename(cx);
        }
    }
}

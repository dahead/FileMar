//! The file list of one tab: loading (streamed from a worker), sorting and hiding on index vectors, selection,
//! and the five views (details, list, tiles, medium and large icons), all virtualized – only visible rows are
//! drawn. Navigation, reloading and the cache of recently shown folders are in [`nav`]; what the commands do with
//! the list is in [`actions`].

mod actions;
mod columns;
mod compare;
mod custom;
mod details;
mod drag;
mod filtering;
mod folder_sizes;
pub mod format;
mod git;
mod grid;
mod keys;
mod layout;
mod links;
mod loader;
mod nav;
mod paint;
mod pointer;
mod rename;
pub mod search;
mod search_live;
mod selection;
mod show;

pub use details::type_fallback;
pub use drag::CutMark;
pub use filtering::FindState;
pub use search::Scope;

use crate::icons::Icons;
use crate::theme::Palette;
use egui::Vec2;
use filemar_core::folder_colors::Rgb;
use filemar_core::listing::Listing;
use filemar_core::listing::changes::{Change, NameIndex};
use filemar_core::listing::sort::{self, SortOrder};
use filemar_core::settings::{Settings, ViewMode};
use filemar_core::undo::UndoEntry;
use filemar_platform::{DiskSpace, Location, LocationGroup, Platform};
use layout::Layout;
use loader::{Loader, Msg};
use nav::Snapshot;
use selection::Selection;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, OnceLock};

/// Up to this many items the order is re-sorted with every streamed batch; larger folders show the batches in
/// arrival order and sort once at the end (a few ms instead of one sort per batch).
const SORT_EACH_BATCH: usize = 4096;

/// What the list needs from the app for one frame.
pub struct Env<'a> {
    pub settings: &'a mut Settings,
    pub icons: &'a mut Icons,
    pub palette: &'static Palette,
    /// Items cut to the clipboard (shown faded).
    pub cut: Option<&'a CutMark>,
    /// The list may take keys (no dialog open).
    pub keyboard: bool,
    /// Set when the list changed a setting (sort, view, columns) that must be saved.
    pub settings_changed: bool,
}

/// What the list asks of its tab or window.
pub enum ListRequest {
    OpenInNewTab(PathBuf),
    /// These files were opened (recent files).
    Opened(Vec<PathBuf>),
    /// Something the user can undo happened (rename, new folder).
    Undo(UndoEntry),
}

/// Results of background work started by the list (opening files, renaming, disk space).
enum Async {
    Error(String),
    /// Text for the clipboard (hashes), with the message for the status bar.
    Copy(String, String),
    Renamed {
        folder: PathBuf,
        old: String,
        new: String,
    },
    /// A new folder or file was created (it is selected and renamed next).
    Created(String),
    Disk(PathBuf, Option<DiskSpace>),
    /// Watcher changes of the folder, with the entries' metadata read on a worker.
    Changes(PathBuf, Vec<Change>),
    /// Search hits (of this load generation) that no longer exist.
    ResultsGone(u64, Vec<u32>),
    /// Total size of folder item (load generation, item, bytes).
    FolderSize(u64, u32, u64),
    /// Git status of a folder (None: not in a repository).
    Git(PathBuf, Option<filemar_core::git::FolderStatus>),
}

pub struct FileList {
    platform: &'static dyn Platform,
    ctx: egui::Context,
    folder: PathBuf,
    mode: ViewMode,
    listing: Listing,
    /// All items, sorted.
    order: Vec<u32>,
    /// Display names by item name in This PC ("Data (/dev/sda1)" for `/mnt/data`), from its last read.
    labels: Vec<(String, String)>,
    /// Shown items in order (hidden items removed unless shown).
    view: Vec<u32>,
    sel: Selection,
    sort: SortOrder,
    show_hidden: bool,
    loader: Option<Loader>,
    /// The running load replaces the shown items only when complete (refresh, cached folder): no flicker.
    reloading: bool,
    /// The folder changed while this tab was in the background: reload when it is shown.
    stale: bool,
    error: Option<String>,
    /// Message for the status bar (e.g. a file that could not be opened) and whether it is an error.
    message: Option<(String, bool)>,
    /// Folders whose size was calculated.
    sized: folder_sizes::SizedDirs,
    /// Opening this many files waits for the user's confirmation (the window asks).
    confirm_open: Option<usize>,
    /// After a reload: select these names again (refresh keeps the selection, rename selects the new name).
    reselect: Option<Vec<String>>,
    /// Start renaming the reselected item (a new folder or file).
    rename_after_reselect: bool,
    colors: FolderColorMap,
    locations: Arc<OnceLock<Vec<Location>>>,
    cloud: Option<bool>,
    git: git::GitView,
    /// Marks of "Compare the two lists", indexed like the listing.
    compare: Option<Vec<filemar_core::compare::CompareMark>>,
    /// Bumped whenever the shown items change (compare marks follow it).
    view_version: u64,
    disk: Option<DiskSpace>,
    /// Name → item index for applying watcher changes; reset whenever the listing is replaced.
    names: NameIndex,
    /// Items deleted since the listing was read (they stay in the arena until the next full read).
    removed: usize,
    /// Recently shown folders of this tab, newest last (back/forward and up show them at once).
    cache: VecDeque<Snapshot>,
    /// The folder left by the last navigation, until the tab records it in its history.
    navigated_from: Option<PathBuf>,
    requests: Vec<ListRequest>,
    /// Geometry of the last frame, for keyboard navigation.
    layout: Layout,
    /// Screen position of the content origin in the last frame (anchors the keyboard-opened context menu).
    origin: egui::Pos2,
    viewport: Vec2,
    scroll_offset: Vec2,
    /// Set the scroll position in the next frame (new folder: top; cached folder: where it was).
    scroll_reset: Option<Vec2>,
    /// Scroll the row of this item into view in the next frame.
    scroll_to: Option<u32>,
    /// The keyboard was used last: show the focus ring on the cursor item.
    keyboard_focus: bool,
    pointer: pointer::PointerState,
    /// Row of the folder item a drag is over (drawn as the drop target).
    drop_row: Option<usize>,
    cut: drag::CutItems,
    header: columns::HeaderState,
    type_ahead: keys::TypeAhead,
    rename: Option<rename::Rename>,
    async_tx: Sender<Async>,
    async_rx: Receiver<Async>,
    /// Bumped whenever other items are shown (navigation, reload); the window drops the item icons of the old
    /// folder when it changes.
    load_generation: u64,
    /// Search box: filter text, scope and quick filters.
    find: FindState,
    /// Search results shown instead of the folder's items.
    search: Option<search::Results>,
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
    /// A list showing `folder`; `tab_view` is the view the tab had (restored session), if any.
    pub fn new(
        platform: &'static dyn Platform,
        ctx: egui::Context,
        folder: PathBuf,
        settings: &Settings,
        locations: Arc<OnceLock<Vec<Location>>>,
        tab_view: Option<ViewMode>,
    ) -> Self {
        let (async_tx, async_rx) = channel();
        let mut list = Self {
            platform,
            ctx,
            folder: PathBuf::new(),
            mode: settings.default_view,
            listing: Listing::default(),
            order: Vec::new(),
            labels: Vec::new(),
            view: Vec::new(),
            sel: Selection::default(),
            sort: settings.sort,
            show_hidden: settings.show_hidden,
            loader: None,
            reloading: false,
            stale: false,
            error: None,
            message: None,
            confirm_open: None,
            sized: Default::default(),
            reselect: None,
            rename_after_reselect: false,
            colors: FolderColorMap::default(),
            locations,
            cloud: None,
            git: Default::default(),
            compare: None,
            view_version: 0,
            disk: None,
            names: NameIndex::default(),
            removed: 0,
            cache: VecDeque::new(),
            navigated_from: None,
            requests: Vec::new(),
            layout: Layout::details(0.0, crate::theme::metrics::ICON_SMALL),
            origin: egui::Pos2::ZERO,
            viewport: Vec2::ZERO,
            scroll_offset: Vec2::ZERO,
            scroll_reset: None,
            scroll_to: None,
            keyboard_focus: false,
            pointer: Default::default(),
            drop_row: None,
            cut: Default::default(),
            header: Default::default(),
            type_ahead: Default::default(),
            rename: None,
            async_tx,
            async_rx,
            load_generation: 0,
            find: FindState::default(),
            search: None,
            buf: String::new(),
        };
        list.navigate(folder, settings);
        list.navigated_from = None;
        if let Some(view) = tab_view {
            list.mode = settings.view_for(&list.folder, platform.path_case(), Some(view));
        }
        list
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

    pub fn is_loading(&self) -> bool {
        self.loader.is_some()
    }

    pub fn load_generation(&self) -> u64 {
        self.load_generation
    }

    /// The folder left by the last navigation (for the tab's history), once.
    pub fn take_navigation(&mut self) -> Option<PathBuf> {
        self.navigated_from.take()
    }

    pub fn take_requests(&mut self) -> std::vec::Drain<'_, ListRequest> {
        self.requests.drain(..)
    }

    /// Takes streamed batches and results of background work.
    /// Takes finished background work of a tab that is not shown (its spinner stops, no work piles up).
    pub fn receive_in_background(&mut self, settings: &Settings) {
        if self.loader.is_some() {
            self.receive(settings);
        }
    }

    fn receive(&mut self, settings: &Settings) {
        while let Ok(msg) = self.async_rx.try_recv() {
            match msg {
                Async::Error(e) => self.message = Some((e, true)),
                Async::Copy(text, message) => {
                    self.ctx.copy_text(text);
                    self.message = Some((message, false));
                }
                Async::Renamed { folder, old, new } => {
                    if !self.rename_in_results(&folder, &old, &new) {
                        self.refresh();
                        self.reselect = Some(vec![new.clone()]);
                    }
                    let entry = UndoEntry::Rename { folder, pairs: vec![(old, new)] };
                    self.requests.push(ListRequest::Undo(entry));
                }
                Async::Created(name) => {
                    self.refresh();
                    let path = self.folder.join(&name);
                    self.reselect = Some(vec![name]);
                    self.rename_after_reselect = true;
                    self.requests.push(ListRequest::Undo(UndoEntry::Created { paths: vec![path] }));
                }
                Async::Disk(folder, space) if folder == self.folder => self.disk = space,
                Async::Disk(..) => {}
                Async::Changes(folder, changes) if folder == self.folder => {
                    self.apply_changes(&changes, settings);
                    self.fetch_git();
                }
                Async::Git(folder, status) => self.receive_git(folder, status),
                Async::Changes(..) => {}
                Async::ResultsGone(generation, gone) => self.remove_results(generation, &gone),
                Async::FolderSize(generation, item, bytes) => self.set_folder_size(generation, item, bytes),
            }
        }
        let mut changed = false;
        let mut done = None;
        while let Some(msg) = self.loader.as_ref().and_then(Loader::poll) {
            match msg {
                Msg::Batch(batch) => {
                    let start = self.listing.len() as u32;
                    self.listing.append(batch);
                    self.reset_names();
                    self.order.extend(start..self.listing.len() as u32);
                    self.sel.resize(self.listing.len());
                    changed = true;
                }
                Msg::Complete { listing, order, sort } => {
                    self.listing = listing;
                    self.reset_names();
                    self.order = order;
                    self.sel.reset(self.listing.len());
                    if sort != self.sort {
                        sort::sort_indices(&self.listing, &mut self.order, self.sort);
                    }
                    self.rebuild_view();
                }
                Msg::Labels(labels) => self.labels = labels,
                Msg::Done(result) => {
                    done = Some(result);
                    break;
                }
            }
        }
        if let Some(result) = done {
            self.loader = None;
            self.error = result.err();
            if !std::mem::take(&mut self.reloading) || self.error.is_some() {
                self.resort();
            }
            self.update_colors(settings);
            self.apply_reselect();
        } else if changed {
            if self.listing.len() <= SORT_EACH_BATCH {
                self.resort();
            } else {
                self.rebuild_view();
            }
        }
    }

    /// Follows settings changed elsewhere (menu, other windows): sort order, hidden items.
    fn sync_settings(&mut self, settings: &Settings) {
        if self.show_hidden != settings.show_hidden {
            self.show_hidden = settings.show_hidden;
            self.rebuild_view();
        }
        if self.sort != settings.sort {
            self.sort = settings.sort;
            self.resort();
        }
    }

    fn resort(&mut self) {
        sort::sort_indices(&self.listing, &mut self.order, self.sort);
        self.rebuild_view();
    }

    fn rebuild_view(&mut self) {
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
    }

    /// Selects these names once the running reload is done (new items from extract or compress).
    pub fn reselect_names(&mut self, names: Vec<String>) {
        if !names.is_empty() {
            self.reselect = Some(names);
        }
    }

    fn apply_reselect(&mut self) {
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
        self.scroll_to = first;
        if rename && first.is_some() {
            self.begin_rename();
        }
    }

    fn update_colors(&mut self, settings: &Settings) {
        let colors = &settings.folder_colors;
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
}

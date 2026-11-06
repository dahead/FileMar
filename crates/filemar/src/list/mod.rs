//! The file list of one folder: loading (streamed from a worker), sorting and hiding on index vectors, selection,
//! and the five views (details, list, tiles, medium and large icons), all virtualized – only visible rows are
//! drawn. What the commands do with it is in [`actions`].

mod actions;
mod columns;
mod details;
pub mod format;
mod grid;
mod keys;
mod layout;
mod loader;
mod paint;
mod pointer;
mod rename;
mod selection;
mod show;

use crate::icons::Icons;
use crate::theme::Palette;
use egui::Vec2;
use filemar_core::folder_colors::Rgb;
use filemar_core::listing::Listing;
use filemar_core::listing::sort::{self, SortOrder};
use filemar_core::settings::{Settings, ViewMode};
use filemar_platform::{LocationGroup, Platform};
use layout::Layout;
use loader::{Loader, Msg};
use selection::Selection;
use std::collections::HashMap;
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
    /// Set when the list changed a setting (sort, view, columns) that must be saved.
    pub settings_changed: bool,
}

/// Results of background work started by the list (opening files, renaming).
enum Async {
    Error(String),
    Renamed(String),
}

pub struct FileList {
    platform: &'static dyn Platform,
    ctx: egui::Context,
    folder: PathBuf,
    mode: ViewMode,
    listing: Listing,
    /// All items, sorted.
    order: Vec<u32>,
    /// Shown items in order (hidden items removed unless shown).
    view: Vec<u32>,
    sel: Selection,
    sort: SortOrder,
    show_hidden: bool,
    loader: Option<Loader>,
    /// Refresh: the new listing is collected here and replaces the shown one when complete (no flicker).
    incoming: Option<Listing>,
    error: Option<String>,
    /// Message for the status bar (e.g. a file that could not be opened).
    message: Option<String>,
    /// After a reload: select these names again (refresh keeps the selection, rename selects the new name).
    reselect: Option<Vec<String>>,
    colors: FolderColorMap,
    cloud_roots: Arc<OnceLock<Vec<PathBuf>>>,
    cloud: Option<bool>,
    /// Geometry of the last frame, for keyboard navigation.
    layout: Layout,
    viewport: Vec2,
    /// Scroll the row of this item into view in the next frame.
    scroll_to: Option<u32>,
    reset_scroll: bool,
    /// The keyboard was used last: show the focus ring on the cursor item.
    keyboard_focus: bool,
    pointer: pointer::PointerState,
    header: columns::HeaderState,
    type_ahead: keys::TypeAhead,
    rename: Option<rename::Rename>,
    async_tx: Sender<Async>,
    async_rx: Receiver<Async>,
    /// Bumped on every (re)load; the icon cache drops the item icons of the old folder when it changes.
    load_generation: u64,
    icons_generation: u64,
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
    pub fn new(platform: &'static dyn Platform, ctx: egui::Context, folder: PathBuf, settings: &Settings) -> Self {
        let (async_tx, async_rx) = channel();
        let cloud_roots = Arc::new(OnceLock::new());
        let roots = cloud_roots.clone();
        let repaint = ctx.clone();
        // Sidebar locations can take a moment (registry, mounts): read once in the background.
        let _ = std::thread::Builder::new().name("cloud-roots".into()).spawn(move || {
            let list = platform.locations();
            let _ = roots.set(list.into_iter().filter(|l| l.group == LocationGroup::Cloud).map(|l| l.path).collect());
            repaint.request_repaint();
        });
        let mut list = Self {
            platform,
            ctx,
            folder: PathBuf::new(),
            mode: settings.default_view,
            listing: Listing::default(),
            order: Vec::new(),
            view: Vec::new(),
            sel: Selection::default(),
            sort: settings.sort,
            show_hidden: settings.show_hidden,
            loader: None,
            incoming: None,
            error: None,
            message: None,
            reselect: None,
            colors: FolderColorMap::default(),
            cloud_roots,
            cloud: None,
            layout: Layout::details(0.0),
            viewport: Vec2::ZERO,
            scroll_to: None,
            reset_scroll: false,
            keyboard_focus: false,
            pointer: Default::default(),
            header: Default::default(),
            type_ahead: Default::default(),
            rename: None,
            async_tx,
            async_rx,
            load_generation: 0,
            icons_generation: 0,
            buf: String::new(),
        };
        list.navigate(folder, settings);
        list
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn mode(&self) -> ViewMode {
        self.mode
    }

    /// Shows `folder` (reads it in the background).
    pub fn navigate(&mut self, folder: PathBuf, settings: &Settings) {
        self.mode = settings.view_for(&folder, self.platform.path_case(), None);
        self.folder = folder;
        self.reselect = None;
        self.cloud = None;
        self.reset_scroll = true;
        self.start_loading(false);
    }

    /// Reads the folder again, keeping the selection and scroll position.
    pub fn refresh(&mut self) {
        let names: Vec<String> =
            self.sel.in_order(&self.view).map(|i| self.listing.name(i as usize).to_owned()).collect();
        self.start_loading(true);
        self.reselect = Some(names);
    }

    /// Starts reading the folder; `keep` leaves the current items on screen until the new listing is complete.
    fn start_loading(&mut self, keep: bool) {
        if keep {
            self.incoming = Some(Listing::default());
        } else {
            self.incoming = None;
            self.listing = Listing::default();
            self.order.clear();
            self.view.clear();
            self.sel.reset(0);
        }
        self.error = None;
        self.message = None;
        self.rename = None;
        self.pointer = Default::default();
        self.colors = FolderColorMap::default();
        self.load_generation += 1;
        let reader = self.platform.dir_reader();
        self.loader = Some(Loader::start(self.folder.clone(), reader, self.ctx.clone()));
    }

    pub fn is_loading(&self) -> bool {
        self.loader.is_some()
    }

    /// Takes streamed batches and results of background work.
    fn receive(&mut self, settings: &Settings) {
        while let Ok(msg) = self.async_rx.try_recv() {
            match msg {
                Async::Error(e) => self.message = Some(e),
                Async::Renamed(name) => {
                    self.refresh();
                    self.reselect = Some(vec![name]);
                }
            }
        }
        let mut changed = false;
        let mut done = None;
        while let Some(msg) = self.loader.as_ref().and_then(Loader::poll) {
            match msg {
                Msg::Batch(batch) => {
                    if let Some(incoming) = &mut self.incoming {
                        incoming.append(batch);
                        continue;
                    }
                    let start = self.listing.len() as u32;
                    self.listing.append(batch);
                    self.order.extend(start..self.listing.len() as u32);
                    self.sel.resize(self.listing.len());
                    changed = true;
                }
                Msg::Done(result) => {
                    done = Some(result);
                    break;
                }
            }
        }
        if let Some(result) = done {
            self.loader = None;
            if let Some(incoming) = self.incoming.take() {
                self.listing = incoming;
                self.order.clear();
                self.order.extend(0..self.listing.len() as u32);
                self.sel.reset(self.listing.len());
            }
            self.error = result.err();
            self.resort();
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

    /// Follows settings changed elsewhere (menu, other code): sort order, hidden items.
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
        self.view.clear();
        if self.show_hidden {
            self.view.extend_from_slice(&self.order);
        } else {
            let items = self.listing.items();
            self.view.extend(self.order.iter().copied().filter(|&i| !items[i as usize].is_hidden()));
        }
    }

    fn apply_reselect(&mut self) {
        let Some(names) = self.reselect.take() else { return };
        if names.is_empty() {
            return;
        }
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
        let Some(roots) = self.cloud_roots.get() else { return false };
        let case = self.platform.path_case();
        let cloud = roots.iter().any(|root| case.is_under(&self.folder, root));
        self.cloud = Some(cloud);
        cloud
    }
}

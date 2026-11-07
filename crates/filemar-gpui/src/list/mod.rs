//! The file list of one tab: loading (streamed from a worker), sorting and hiding on index vectors, selection, and
//! the details view, virtualized with GPUI's `uniform_list` – only visible rows are built. Painting is in [`view`].

mod current;
pub mod format;
mod keys;
mod loader;
mod ops_api;
mod selection;
mod view;

use crate::theme::Palette;
use filemar_core::listing::Listing;
use filemar_core::listing::sort::{self, SortOrder};
use filemar_core::settings::Settings;
use filemar_platform::Platform;
use futures::StreamExt as _;
use gpui::{Context, EventEmitter, FocusHandle, Pixels, Point, Task, UniformListScrollHandle};
use loader::{Loader, Msg, Wake};
use selection::Selection;
use std::path::PathBuf;
use std::sync::Arc;

/// Up to this many items the order is re-sorted with every streamed batch; larger folders show the batches in
/// arrival order and sort once at the end (a few ms instead of one sort per batch).
const SORT_EACH_BATCH: usize = 4096;

/// What the list tells its tab.
pub enum ListEvent {
    /// The list opened another folder by itself (double click, Backspace): record it in the history.
    Navigated { from: PathBuf, to: PathBuf },
    /// The list shows this folder (any reason).
    Shown(PathBuf),
    /// Right click (or the Menu key) at this window position: the window shows the context menu.
    ContextMenu(Point<Pixels>),
}

impl EventEmitter<ListEvent> for FileList {}

pub struct FileList {
    platform: &'static dyn Platform,
    folder: PathBuf,
    listing: Listing,
    /// All items, sorted.
    order: Vec<u32>,
    /// Shown items in order (hidden items removed unless shown).
    view: Vec<u32>,
    sel: Selection,
    sort: SortOrder,
    show_hidden: bool,
    loader: Option<Loader>,
    /// The read failed: a message for the user instead of the items.
    error: Option<String>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    /// Called by loader threads; wakes [`FileList::pump`].
    wake: Wake,
    _pump: Task<()>,
    type_ahead: keys::TypeAhead,
    /// Name of the item to select once the folder is read (the folder we came from when going up).
    reselect: Option<std::ffi::OsString>,
    /// The palette of the last render (rows are built inside it).
    palette: &'static Palette,
    /// Reused text buffer for formatting cells.
    buf: String,
    /// The drag of this list's rows (filled with the selection when a drag starts).
    file_drag: crate::drop::FileDrag,
}

impl FileList {
    pub fn new(platform: &'static dyn Platform, settings: &Settings, cx: &mut Context<Self>) -> Self {
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<()>();
        let wake: Wake = Arc::new(move || {
            let _ = tx.unbounded_send(());
        });
        // One foreground task drains the loader whenever a worker signals; wake-ups that piled up are merged.
        let pump = cx.spawn(async move |this, cx| {
            while rx.next().await.is_some() {
                while rx.try_recv().is_ok() {}
                if this.update(cx, |list, cx| list.drain(cx)).is_err() {
                    break;
                }
            }
        });
        FileList {
            platform,
            folder: PathBuf::new(),
            listing: Listing::default(),
            order: Vec::new(),
            view: Vec::new(),
            sel: Selection::default(),
            sort: settings.sort,
            show_hidden: settings.show_hidden,
            loader: None,
            error: None,
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
            wake,
            _pump: pump,
            type_ahead: keys::TypeAhead::default(),
            reselect: None,
            palette: crate::theme::palettes::light(),
            buf: String::new(),
            file_drag: crate::drop::FileDrag::new(),
        }
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    pub fn folder(&self) -> &std::path::Path {
        &self.folder
    }

    pub fn shown_count(&self) -> usize {
        self.view.len()
    }

    pub fn selected_count(&self) -> usize {
        self.sel.count()
    }

    pub fn is_loading(&self) -> bool {
        self.loader.is_some()
    }

    /// Opens `folder` and records the move in the tab's history ([`ListEvent::Navigated`]).
    pub fn navigate(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        let from = self.folder.clone();
        self.show_folder(folder.clone(), cx);
        cx.emit(ListEvent::Navigated { from, to: folder });
    }

    /// Shows `folder` without recording it (back / forward, first show): the old items go at once, the new ones
    /// stream in.
    pub fn show_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        cx.emit(ListEvent::Shown(folder.clone()));
        self.reselect = self
            .folder
            .strip_prefix(&folder)
            .ok()
            .and_then(|rest| rest.components().next())
            .map(|c| c.as_os_str().to_owned());
        self.folder = folder.clone();
        self.listing = Listing::default();
        self.order.clear();
        self.view.clear();
        self.sel.reset(0);
        self.error = None;
        self.scroll.scroll_to_item(0, gpui::ScrollStrategy::Top);
        self.loader = Some(Loader::start(folder, self.platform.dir_reader(), self.wake.clone(), None));
        cx.notify();
    }

    /// Opens the parent folder and puts the cursor on the folder that was shown.
    pub fn go_up(&mut self, cx: &mut Context<Self>) {
        if let Some(parent) = self.folder.parent().map(PathBuf::from) {
            self.navigate(parent, cx);
        }
    }

    /// Reads the shown folder again.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let folder = self.folder.clone();
        self.show_folder(folder, cx);
    }

    pub fn set_show_hidden(&mut self, show: bool, cx: &mut Context<Self>) {
        self.show_hidden = show;
        self.rebuild_view();
        cx.notify();
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.sel.select_all(&self.view);
        cx.notify();
    }

    pub fn invert_selection(&mut self, cx: &mut Context<Self>) {
        self.sel.invert(&self.view);
        cx.notify();
    }

    /// Opens the focused item (Enter).
    pub fn open_cursor(&mut self, cx: &mut Context<Self>) {
        if let Some(row) = self.sel.cursor.and_then(|c| selection::row_of(&self.view, c)) {
            self.open_row(row, cx);
        }
    }

    /// Takes every waiting loader message.
    fn drain(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        while let Some(msg) = self.loader.as_ref().and_then(Loader::poll) {
            changed = true;
            match msg {
                Msg::Batch(batch) => self.add_batch(batch),
                Msg::Complete { listing, order, sort } => {
                    self.listing = listing;
                    self.order = order;
                    self.sort = sort;
                }
                Msg::Labels(_) => {}
                Msg::Done(result) => {
                    self.loader = None;
                    if let Err(message) = result {
                        self.error = Some(message);
                    }
                    if self.listing.len() > SORT_EACH_BATCH {
                        sort::sort_indices(&self.listing, &mut self.order, self.sort);
                    }
                    self.rebuild_view();
                    // The listing may have arrived in this drain (`Complete`): the selection must cover it.
                    self.sel.resize(self.listing.len());
                    // Going up: the folder we came from gets the cursor.
                    if let Some(name) = self.reselect.take()
                        && let Some(item) = self.listing.find(&name)
                        && let Some(row) = selection::row_of(&self.view, item as u32)
                    {
                        self.sel.select_only(item as u32);
                        self.scroll.scroll_to_item(row, gpui::ScrollStrategy::Center);
                    }
                }
            }
        }
        if changed {
            self.sel.resize(self.listing.len());
            self.rebuild_view();
            cx.notify();
        }
    }

    fn add_batch(&mut self, batch: Listing) {
        let start = self.listing.len() as u32;
        self.listing.append(batch);
        self.order.extend(start..self.listing.len() as u32);
        if self.listing.len() <= SORT_EACH_BATCH {
            sort::sort_indices(&self.listing, &mut self.order, self.sort);
        }
    }

    /// The shown items: the sorted order without hidden items (unless they are shown) and removed ones.
    fn rebuild_view(&mut self) {
        let listing = &self.listing;
        let show_hidden = self.show_hidden;
        self.view.clear();
        self.view.extend(self.order.iter().copied().filter(|&i| {
            let item = listing.item(i as usize);
            !item.is_removed() && (show_hidden || !item.is_hidden())
        }));
    }

    /// Sorts by `order` (header click); the selection stays because it is kept by item.
    pub fn set_sort(&mut self, order: SortOrder, cx: &mut Context<Self>) {
        self.sort = order;
        sort::sort_indices(&self.listing, &mut self.order, order);
        self.rebuild_view();
        cx.notify();
    }

    /// Opens the item at `row`: folders in this list, files with their default program.
    fn open_row(&mut self, row: usize, cx: &mut Context<Self>) {
        let Some(&item) = self.view.get(row) else { return };
        let path = self.listing.path(&self.folder, item as usize);
        if self.listing.item(item as usize).is_dir() {
            self.navigate(path, cx);
        } else {
            let platform = self.platform;
            // Opening may block (file associations, network); never on the UI thread.
            std::thread::spawn(move || {
                if let Err(e) = platform.open(&path, filemar_platform::ParentWindow(0)) {
                    eprintln!("cannot open {}: {e}", path.display());
                }
            });
        }
    }
}

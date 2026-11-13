//! Navigation and (re)loading of the list, and the cache of recently shown folders: leaving a folder keeps its
//! items, order, selection and scroll position; coming back (back, forward, up) shows them at once and re-reads the
//! folder in the background, replacing the items only when the new listing is complete.

use super::geom::V2;
use super::loader::Loader;
use super::receive::Async;
use super::selection::Selection;
use super::{FileList, FolderColorMap, ListEvent};
use crate::shared::Shared;
use crate::watch::{Changed, FolderWatch};
use filemar_core::listing::Listing;
use filemar_core::listing::changes::{self, Change, NameIndex};
use filemar_core::listing::sort::SortOrder;
use filemar_platform::DiskSpace;
use gpui::Context;
use std::path::PathBuf;

/// Folders kept per list.
const CACHED_FOLDERS: usize = 8;

/// A folder that was shown before.
pub(super) struct Snapshot {
    folder: PathBuf,
    listing: Listing,
    order: Vec<u32>,
    sort: SortOrder,
    sel: Selection,
    scroll: V2,
    disk: Option<DiskSpace>,
    /// When it was stashed (the memory budget drops the oldest first, `budget.rs`).
    pub(super) stashed: std::time::Instant,
}

impl Snapshot {
    /// Heap bytes it keeps.
    pub(super) fn heap_bytes(&self) -> usize {
        self.listing.heap_bytes() + self.order.capacity() * size_of::<u32>()
    }
}

impl FileList {
    /// Shows `folder` (from the cache at once, else read in the background) and records the navigation for the
    /// tab's history ([`ListEvent::Navigated`]).
    pub fn navigate(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        let from = self.folder.clone();
        self.show_folder(folder, cx);
        if !from.as_os_str().is_empty() {
            cx.emit(ListEvent::Navigated { from, to: self.folder.clone() });
        }
    }

    /// Shows `folder` without recording it in the history (back / forward, first show).
    pub fn show_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        if self.search.take().is_some() {
            // Search results are not cached (the folder's own items already are).
            self.folder = PathBuf::new();
        }
        self.reset_find();
        self.forget_unloaded();
        self.scroll.after_load = None;
        self.stash();
        let case = self.platform.path_case();
        let plugin_view = super::plugin_folder::default_view(&folder);
        self.mode = Shared::get(cx).settings.view_for(&folder, case, plugin_view);
        self.reselect = None;
        self.cloud = None;
        self.stale = false;
        self.rename = None;
        let cached = self.cache.iter().rposition(|s| case.eq(&s.folder.to_string_lossy(), &folder.to_string_lossy()));
        if let Some(snapshot) = cached.and_then(|i| self.cache.remove(i)) {
            self.folder = snapshot.folder;
            self.listing = snapshot.listing;
            self.reset_names();
            self.order = snapshot.order;
            self.sel = snapshot.sel;
            self.disk = snapshot.disk;
            self.scroll.reset_to = Some(snapshot.scroll);
            if snapshot.sort != self.sort {
                self.resort();
            } else {
                self.rebuild_view();
            }
            self.update_colors(cx);
            self.load_generation += 1;
            self.refresh(cx);
        } else {
            self.folder = folder;
            self.disk = None;
            self.scroll.reset_to = Some(V2::ZERO);
            self.apply_plugin_defaults(cx);
            self.start_loading(false);
            self.fetch_disk_space();
            self.notify_plugins(super::plugin_view::FOLDER_SHOWN, || super::plugin_view::Changed::Any, cx);
        }
        self.watch_folder(cx);
        cx.emit(ListEvent::Shown(self.folder.clone()));
        cx.notify();
    }

    /// Registers the shown folder with the folder watcher (ZIP and virtual folders are not watched).
    pub(super) fn watch_folder(&self, cx: &mut Context<Self>) {
        let f = &self.folder;
        let watchable = !f.as_os_str().is_empty()
            && !crate::archive::in_archive(f)
            && !filemar_core::virtual_folder::is_virtual(f)
            && self.search.is_none();
        FolderWatch::show(cx.entity().downgrade(), watchable.then_some(f.as_path()), cx);
    }

    /// Moves the shown folder into the cache (only a complete listing is worth keeping).
    pub(super) fn stash(&mut self) {
        // A plugin's virtual folders are read again each time (their items' paths are not part of the snapshot).
        if self.folder.as_os_str().is_empty()
            || self.loader.is_some()
            || self.error.is_some()
            || self.in_plugin_folder()
        {
            return;
        }
        if self.cache.len() == CACHED_FOLDERS {
            self.cache.pop_front();
        }
        self.cache.push_back(Snapshot {
            folder: std::mem::take(&mut self.folder),
            listing: std::mem::take(&mut self.listing),
            order: std::mem::take(&mut self.order),
            sort: self.sort,
            sel: std::mem::take(&mut self.sel),
            scroll: self.scroll.offset,
            disk: self.disk,
            stashed: std::time::Instant::now(),
        });
        self.view.clear();
        self.reset_names();
    }

    pub(super) fn reset_names(&mut self) {
        self.names = NameIndex::default();
        self.removed = 0;
    }

    /// Reads the folder again, keeping the items on screen, the selection and the scroll position.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.is_unloaded() {
            // Read when shown (`reload_if_stale`).
            return;
        }
        if let Some(r) = &self.search {
            let (scope, query) = (r.scope, r.query.clone());
            self.run_search(scope, &query);
            cx.notify();
            return;
        }
        self.apply_plugin_defaults(cx);
        let names: Vec<String> = if self.in_plugin_folder() {
            Vec::new()
        } else {
            self.sel.in_order(&self.view).map(|i| self.listing.name(i as usize).to_owned()).collect()
        };
        self.start_loading(true);
        if !self.keep_plugin_selection() {
            self.reselect = Some(names);
        }
        self.notify_plugins(super::plugin_view::FOLDER_REFRESHED, || super::plugin_view::Changed::Any, cx);
        cx.notify();
    }

    /// The watcher saw changes in the folder: the changed entries are read on a worker and merged in
    /// ([`Self::apply_changes`]). A folder still loading, or a whole-folder change, reloads instead – a list that is
    /// not shown reloads when it is shown again.
    pub fn folder_changed(&mut self, changed: Changed, cx: &mut Context<Self>) {
        if self.search.is_some() || self.is_unloaded() {
            return; // the results stay as found; an unloaded list reads the folder when shown
        }
        let names = match changed {
            Changed::Entries(names) if self.loader.is_none() && self.error.is_none() => names,
            _ => {
                self.stale = true;
                cx.notify();
                return;
            }
        };
        let (reader, folder, send) = (self.platform.dir_reader(), self.folder.clone(), self.sender());
        let _ = std::thread::Builder::new().name("watch-stat".into()).spawn(move || {
            let mut changes = Vec::with_capacity(names.len());
            reader.stat_names(&folder, &names, &mut |name, meta| changes.push(Change { name: name.to_owned(), meta }));
            send(Async::Changes(folder, changes));
        });
    }

    /// Merges watcher changes into the shown items: no re-read, no full sort; selection and scroll stay.
    pub(super) fn apply_changes(&mut self, changes: &[Change], cx: &mut Context<Self>) {
        if self.loader.is_some() {
            // A read in progress may or may not contain the changes: read once more afterwards.
            self.stale = true;
            return;
        }
        let applied = changes::apply(&mut self.listing, &mut self.order, self.sort, &mut self.names, changes);
        self.sel.resize(self.listing.len());
        for &i in applied.added.iter().filter(|&&i| self.listing.item(i as usize).is_dir()) {
            crate::archive::note_folder(&self.folder, self.listing.os_name(i as usize));
        }
        for &i in &applied.removed {
            self.sel.set(i, false);
            if self.sel.cursor == Some(i) {
                self.sel.cursor = None;
            }
            if self.sel.anchor == Some(i) {
                self.sel.anchor = None;
            }
        }
        self.removed += applied.removed.len();
        self.rebuild_view();
        if !applied.added.is_empty() && !Shared::get(cx).settings.folder_colors.is_empty() {
            self.update_colors(cx);
        }
        // Many deleted items waste memory in the arena: compact with a full read.
        if self.removed > 1024 && self.removed > self.listing.len() / 2 {
            self.refresh(cx);
        }
    }

    /// Called when the list is painted: reloads a folder that changed while it could not be merged.
    pub(super) fn reload_if_stale(&mut self, cx: &mut Context<Self>) {
        if self.stale && self.loader.is_none() && !self.reload_unloaded() {
            self.stale = false;
            self.refresh(cx);
        }
    }

    /// Starts reading the folder; `keep` leaves the current items on screen until the new listing is complete.
    pub(super) fn start_loading(&mut self, keep: bool) {
        if keep && self.loader.is_some() && !self.reloading {
            // A first load is still streaming: it will show the current state anyway.
            return;
        }
        if !keep {
            self.listing = Listing::default();
            self.reset_names();
            self.order.clear();
            self.view.clear();
            self.sel.reset(0);
            self.load_generation += 1;
        }
        self.reloading = keep;
        self.error = None;
        self.message = None;
        if !keep {
            // A reload keeps a rename and a press or rubber band in progress (`follow_items` when it is done).
            self.rename = None;
            self.pointer = Default::default();
            self.colors = FolderColorMap::default();
        }
        let reader = self.platform.dir_reader();
        let sorted = keep.then_some(self.sort);
        let reason = self.plugin_reason();
        self.loader = Some(Loader::start(self.folder.clone(), reader, self.wake.clone(), sorted, reason));
    }

    /// Free space of the folder's volume for the status bar (may block on network paths: worker thread).
    fn fetch_disk_space(&self) {
        let (platform, folder, send) = (self.platform, self.folder.clone(), self.sender());
        let _ = std::thread::Builder::new().name("disk-space".into()).spawn(move || {
            let space = platform.disk_space(&folder);
            send(Async::Disk(folder, space));
        });
    }
}

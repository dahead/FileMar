//! Navigation and (re)loading of the list, and the cache of recently shown folders: leaving a folder keeps its
//! items, order, selection and scroll position; coming back (back, forward, up) shows them at once and re-reads the
//! folder in the background, replacing the items only when the new listing is complete.

use super::loader::Loader;
use super::selection::Selection;
use super::{Async, FileList, FolderColorMap};
use crate::watch::Changed;
use egui::Vec2;
use filemar_core::listing::Listing;
use filemar_core::listing::changes::{self, Change, NameIndex};
use filemar_core::listing::sort::SortOrder;
use filemar_core::settings::Settings;
use filemar_platform::DiskSpace;
use std::path::PathBuf;

/// Folders kept per tab.
const CACHED_FOLDERS: usize = 8;

/// A folder that was shown before.
pub(super) struct Snapshot {
    folder: PathBuf,
    listing: Listing,
    order: Vec<u32>,
    sort: SortOrder,
    sel: Selection,
    scroll: Vec2,
    disk: Option<DiskSpace>,
}

impl FileList {
    /// Shows `folder` (from the cache at once, else read in the background) and records the navigation for the
    /// tab's history.
    pub fn navigate(&mut self, folder: PathBuf, settings: &Settings) {
        if !self.folder.as_os_str().is_empty() {
            self.navigated_from = Some(self.folder.clone());
        }
        self.show_folder(folder, settings);
    }

    /// Shows `folder` without recording it in the history (back / forward).
    pub fn show_folder(&mut self, folder: PathBuf, settings: &Settings) {
        if self.search.take().is_some() {
            // Search results are not cached (the folder's own items already are).
            self.folder = PathBuf::new();
        }
        self.reset_find();
        self.stash();
        let case = self.platform.path_case();
        self.mode = settings.view_for(&folder, case, None);
        self.reselect = None;
        self.cloud = None;
        self.stale = false;
        let cached = self.cache.iter().rposition(|s| case.eq(&s.folder.to_string_lossy(), &folder.to_string_lossy()));
        if let Some(snapshot) = cached.and_then(|i| self.cache.remove(i)) {
            self.folder = snapshot.folder;
            self.listing = snapshot.listing;
            self.reset_names();
            self.order = snapshot.order;
            self.sel = snapshot.sel;
            self.disk = snapshot.disk;
            self.scroll_reset = Some(snapshot.scroll);
            if snapshot.sort != self.sort {
                self.resort();
            } else {
                self.rebuild_view();
            }
            self.update_colors(settings);
            self.load_generation += 1;
            self.refresh();
            return;
        }
        self.folder = folder;
        self.disk = None;
        self.scroll_reset = Some(Vec2::ZERO);
        self.start_loading(false);
        self.fetch_disk_space();
        self.fetch_git();
    }

    /// Moves the shown folder into the cache (only a complete listing is worth keeping).
    pub(super) fn stash(&mut self) {
        if self.folder.as_os_str().is_empty() || self.loader.is_some() || self.error.is_some() {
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
            scroll: self.scroll_offset,
            disk: self.disk,
        });
        self.view.clear();
        self.reset_names();
    }

    pub(super) fn reset_names(&mut self) {
        self.names = NameIndex::default();
        self.removed = 0;
    }

    /// Reads the folder again, keeping the items on screen, the selection and the scroll position.
    pub fn refresh(&mut self) {
        if let Some(r) = &self.search {
            let (scope, query) = (r.scope, r.query.clone());
            self.run_search(scope, &query);
            return;
        }
        let names: Vec<String> =
            self.sel.in_order(&self.view).map(|i| self.listing.name(i as usize).to_owned()).collect();
        self.start_loading(true);
        self.reselect = Some(names);
        self.fetch_git();
    }

    /// The watcher saw changes in the folder: the changed entries are read on a worker and merged in
    /// ([`Self::apply_changes`]). A background tab, a folder still loading, or a whole-folder change reloads instead.
    pub fn folder_changed(&mut self, changed: Changed, visible: bool) {
        if self.search.is_some() {
            return; // the results stay as found
        }
        let names = match changed {
            Changed::Entries(names) if visible && self.loader.is_none() && self.error.is_none() => names,
            _ => {
                self.stale = true;
                if visible {
                    self.reload_if_stale();
                }
                return;
            }
        };
        let (reader, folder, tx, ctx) =
            (self.platform.dir_reader(), self.folder.clone(), self.async_tx.clone(), self.ctx.clone());
        let _ = std::thread::Builder::new().name("watch-stat".into()).spawn(move || {
            let mut changes = Vec::with_capacity(names.len());
            reader.stat_names(&folder, &names, &mut |name, meta| changes.push(Change { name: name.to_owned(), meta }));
            if tx.send(Async::Changes(folder, changes)).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    /// Merges watcher changes into the shown items: no re-read, no full sort; selection and scroll stay.
    pub(super) fn apply_changes(&mut self, changes: &[Change], settings: &Settings) {
        if self.loader.is_some() {
            // A read in progress may or may not contain the changes: read once more afterwards.
            self.stale = true;
            return;
        }
        let applied = changes::apply(&mut self.listing, &mut self.order, self.sort, &mut self.names, changes);
        self.sel.resize(self.listing.len());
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
        if !applied.added.is_empty() && !settings.folder_colors.is_empty() {
            self.update_colors(settings);
        }
        // Many deleted items waste memory in the arena: compact with a full read.
        if self.removed > 1024 && self.removed > self.listing.len() / 2 {
            self.refresh();
        }
    }

    /// Called when the tab is shown: reloads a folder that changed while the tab was in the background.
    pub(super) fn reload_if_stale(&mut self) {
        if std::mem::take(&mut self.stale) && self.loader.is_none() {
            self.refresh();
        }
    }

    /// Starts reading the folder; `keep` leaves the current items on screen until the new listing is complete.
    fn start_loading(&mut self, keep: bool) {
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
        self.rename = None;
        self.pointer = Default::default();
        if !keep {
            self.colors = FolderColorMap::default();
        }
        let reader = self.platform.dir_reader();
        let sorted = keep.then_some(self.sort);
        self.loader = Some(Loader::start(self.folder.clone(), reader, self.ctx.clone(), sorted));
    }

    /// Free space of the folder's volume for the status bar (may block on network paths: worker thread).
    fn fetch_disk_space(&self) {
        let (platform, folder, tx, ctx) = (self.platform, self.folder.clone(), self.async_tx.clone(), self.ctx.clone());
        let _ = std::thread::Builder::new().name("disk-space".into()).spawn(move || {
            let space = platform.disk_space(&folder);
            if tx.send(Async::Disk(folder, space)).is_ok() {
                ctx.request_repaint();
            }
        });
    }
}

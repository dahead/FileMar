//! Navigation and (re)loading of the list, and the cache of recently shown folders: leaving a folder keeps its
//! items, order, selection and scroll position; coming back (back, forward, up) shows them at once and re-reads the
//! folder in the background, replacing the items only when the new listing is complete.

use super::loader::Loader;
use super::selection::Selection;
use super::{Async, FileList, FolderColorMap};
use egui::Vec2;
use filemar_core::listing::Listing;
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
    }

    /// Moves the shown folder into the cache (only a complete listing is worth keeping).
    fn stash(&mut self) {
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
    }

    /// Reads the folder again, keeping the items on screen, the selection and the scroll position.
    pub fn refresh(&mut self) {
        let names: Vec<String> =
            self.sel.in_order(&self.view).map(|i| self.listing.name(i as usize).to_owned()).collect();
        self.start_loading(true);
        self.reselect = Some(names);
    }

    /// The watcher saw a change in the folder. A background tab reloads when it is shown again.
    pub fn folder_changed(&mut self, visible: bool) {
        if !visible {
            self.stale = true;
        } else if self.rename.is_none() {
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

//! Navigation and (re)loading of the list, and the cache of recently shown folders: leaving a folder keeps its
//! items, order, selection and scroll position; coming back (back, forward, up) shows them at once and re-reads the
//! folder in the background, replacing the items only when the new listing is complete.

use super::colors::FolderColorMap;
use super::geom::V2;
use super::loader::Loader;
use super::receive::Async;
use super::selection::Selection;
use super::{FileList, ListEvent};
use crate::shared::Shared;
use crate::watch::{Changed, FolderWatch, Listener};
use filemar_fs::listing::Listing;
use filemar_fs::listing::{self, Change, NameIndex};
use filemar_fs::listing::{FolderPlacement, SortOrder};
use filemar_fs::listing::{ItemIx, ItemVec};
use filemar_fs::path::LocalPath;
use filemar_platform::DiskSpace;
use gpui::Context;
use std::path::PathBuf;

/// Folders kept per list.
const CACHED_FOLDERS: usize = 8;

/// A folder that was shown before.
pub(super) struct Snapshot {
    folder: PathBuf,
    listing: std::sync::Arc<Listing>,
    order: Vec<ItemIx>,
    sort: SortOrder,
    folders: FolderPlacement,
    sel: Selection,
    scroll: V2,
    disk: Option<DiskSpace>,
    /// A compare view's result and checksums (the loader finds the same result again on the re-read).
    compared: super::compare_view::Compared,
    /// A tag or compare view's real paths by item index, kept with the listing they belong to.
    tagged: ItemVec<LocalPath>,
    /// When it was stashed (the memory budget drops the oldest first, `budget.rs`).
    pub(super) stashed: std::time::Instant,
}

impl Snapshot {
    /// Heap bytes it keeps.
    pub(super) fn heap_bytes(&self) -> usize {
        let paths = self.tagged.capacity() * size_of::<PathBuf>();
        let paths = paths + self.tagged.iter().map(|p| p.as_os_str().len()).sum::<usize>();
        self.listing.heap_bytes() + self.order.capacity() * size_of::<u32>() + paths
    }
}

impl FileList {
    /// Shows `folder` (from the cache at once, else read in the background) and records the navigation for the
    /// tab's history ([`ListEvent::Navigated`]).
    pub(crate) fn navigate(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        let from = self.core.folder().to_path_buf();
        self.show_folder(folder, cx);
        if !from.as_os_str().is_empty() {
            cx.emit(ListEvent::Navigated { from, to: self.core.folder().to_path_buf() });
        }
    }

    /// Shows `folder` without recording it in the history (back / forward, first show).
    pub(crate) fn show_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        // While the landscape still shows the folder being left: where its camera flies from.
        self.with_views(cx, |v, vcx, _| v.scape.made_mut().map(|s| s.leaving(vcx, &folder)));
        if self.search.take().is_some() {
            // Search results are not cached (the folder's own items already are).
            self.core.set_folder(PathBuf::new());
        }
        self.restore_find_scope();
        self.reset_find();
        // Browsing elsewhere lets the books selected below the folder go.
        if !filemar_platform::current().path_case().same_path(self.core.folder(), &folder) {
            self.deep_clear();
        }
        let unloaded = self.forget_unloaded();
        self.core.scroll.after_load = None;
        // An unloaded list has no listing to keep: stashed empty, Back would show a blank list instead of reading.
        if !unloaded {
            self.stash();
        }
        // A selection that was not stashed (still loading, an error) names items of the folder being left: a view
        // entered with the next folder's look must not read it.
        self.core.sel = Default::default();
        // Not stashed (still loading, an error): the result and the paths go now.
        drop(self.take_compared());
        self.tagged = ItemVec::new();
        // A read of the folder shown so far (a first load the stash skipped, or a reload) belongs to that folder:
        // dropping it cancels it, so none of its batches reach the next folder's items.
        self.loader = None;
        self.reloading = false;
        let case = filemar_platform::current().path_case();
        self.reselect = None;
        self.cloud = None;
        self.stale = false;
        self.rename = None;
        // The name tooltip and a pending press name items of the folder shown so far: a cached folder's items
        // would be taken for them (an item number past its end panicked in the next render).
        self.core.pointer.items_replaced(|_| None);
        let cached = self.cache.iter().rposition(|s| case.same_path(&s.folder, &folder));
        if let Some(snapshot) = cached.and_then(|i| self.cache.remove(i)) {
            self.core.set_folder(snapshot.folder);
            self.load_look(cx);
            self.set_listing(snapshot.listing);
            self.reset_names();
            self.order = snapshot.order;
            self.core.sel = snapshot.sel;
            self.disk = snapshot.disk;
            self.compared = snapshot.compared;
            self.tagged = snapshot.tagged;
            self.core.scroll.reset_to = Some(snapshot.scroll);
            if snapshot.sort != self.core.sort || snapshot.folders != self.folders {
                self.resort();
            } else {
                self.rebuild_view();
            }
            self.update_colors(cx);
            self.core.load_generation += 1;
            self.refresh(cx);
        } else {
            self.core.set_folder(folder);
            self.load_look(cx);
            self.disk = None;
            self.core.scroll.reset_to = Some(V2::ZERO);
            if *self.core.place().kind() == filemar_fs::path::PlaceKind::Search {
                // A saved search's view is searched again whenever it is shown.
                self.open_saved_search(cx);
            } else {
                if self.start_loading(false) {
                    // Read ahead at start: what has arrived goes into the first frame.
                    self.receive(cx);
                }
                self.fetch_disk_space();
            }
        }
        self.watch_folder(cx);
        cx.emit(ListEvent::Shown(self.core.folder().to_path_buf()));
        cx.notify();
    }

    /// Registers the shown folder with the folder watcher (ZIP and virtual folders are not watched).
    pub(super) fn watch_folder(&self, cx: &mut Context<Self>) {
        let listener = Listener::new(cx.entity().downgrade(), Self::folder_changed);
        FolderWatch::show(listener, self.plain_folder(), cx);
    }

    /// Moves the shown folder into the cache (only a complete listing is worth keeping).
    pub(super) fn stash(&mut self) {
        if self.core.folder().as_os_str().is_empty() || self.loader.is_some() || self.error.is_some() {
            return;
        }
        if self.cache.len() == CACHED_FOLDERS {
            self.cache.pop_front();
        }
        let listing = self.take_listing();
        let compared = self.take_compared();
        self.cache.push_back(Snapshot {
            folder: self.core.take_folder(),
            listing,
            order: std::mem::take(&mut self.order),
            sort: self.core.sort,
            folders: self.folders,
            sel: std::mem::take(&mut self.core.sel),
            scroll: self.core.scroll.offset,
            disk: self.disk,
            compared,
            tagged: std::mem::take(&mut self.tagged),
            stashed: std::time::Instant::now(),
        });
        self.core.view_mut().clear();
        self.reset_names();
    }

    pub(super) fn reset_names(&mut self) {
        self.core.names = NameIndex::default();
        self.removed = 0;
    }

    /// Reads the folder again, keeping the items on screen, the selection and the scroll position.
    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.is_unloaded() {
            // Read when shown (`reload_if_stale`).
            return;
        }
        if self.in_saved_search() {
            self.open_saved_search(cx);
            cx.notify();
            return;
        }
        if let Some(r) = &self.search {
            let (scope, query) = (r.scope, r.query.clone());
            self.run_search(scope, &query);
            cx.notify();
            return;
        }
        let names: Vec<String> =
            self.core.sel.in_order(self.core.view()).map(|i| self.core.listing.name(i).to_owned()).collect();
        self.start_loading(true);
        self.with_views(cx, |v, _, _| v.metro.made_mut().map(|m| m.refreshed()));
        self.with_views(cx, |v, _, _| v.space.made_mut().map(|s| s.refreshed()));
        // A state not made yet has no scan to tell apart from a refreshed one.
        self.with_views(cx, |v, _, _| v.calendar.made_mut().map(|c| c.refreshed()));
        self.with_views(cx, |v, _, _| v.library.made_mut().map(|l| l.refreshed()));
        self.with_views(cx, |v, _, _| v.timeline.made_mut().map(|t| t.refreshed()));
        self.reselect = Some(names);
        cx.notify();
    }

    /// The watcher saw changes in the folder: the changed entries are read on a worker and merged in
    /// ([`Self::apply_changes`]). A folder still loading, or a whole-folder change, reloads instead – a list that is
    /// not shown reloads when it is shown again.
    pub(crate) fn folder_changed(&mut self, changed: Changed, cx: &mut Context<Self>) {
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
        let (reader, folder, send) =
            (filemar_platform::current().dir_reader(), self.core.folder().to_path_buf(), self.sender());
        let _ = std::thread::Builder::new().name("watch-stat".into()).spawn(move || {
            let mut changes = Vec::with_capacity(names.len());
            reader.stat_names(&folder, &names, &mut |name, meta| changes.push(Change { name: name.to_owned(), meta }));
            send(Async::Changes(folder, changes));
        });
    }

    /// Merges watcher changes into the shown items: no re-read, no full sort; selection and scroll stay.
    pub(super) fn apply_changes(&mut self, changes: &[Change], cx: &mut Context<Self>) {
        if self.search.is_some() {
            // Read before a search started: the shown items are search hits now, which need a folder per item and
            // are kept up to date by the search itself.
            return;
        }
        if self.loader.is_some() {
            // A read in progress may or may not contain the changes: read once more afterwards.
            self.stale = true;
            return;
        }
        // `listing_mut` would borrow all of `self`: the same, field by field.
        self.core.content_version += 1;
        let listing = std::sync::Arc::make_mut(&mut self.core.listing);
        let applied = listing::apply_changes(
            listing,
            &mut self.order,
            self.core.sort,
            self.folders,
            &mut self.core.names,
            changes,
        );
        self.core.sel.resize(self.core.listing.len());
        for &i in applied.added.iter().filter(|&&i| self.core.listing.item(i).is_dir()) {
            crate::archive::note_folder(self.core.folder(), self.core.listing.os_name(i));
        }
        for &i in &applied.removed {
            self.core.sel.set(i, false);
            if self.core.sel.cursor == Some(i) {
                self.core.sel.cursor = None;
            }
            if self.core.sel.anchor == Some(i) {
                self.core.sel.anchor = None;
            }
        }
        self.removed += applied.removed.len();
        // Before the view changes: the timeline and the landscape still know where the gone items stood.
        self.with_views(cx, |v, vcx, cx| v.timeline.made_mut().map(|t| t.changes(vcx, &applied, cx)));
        self.with_views(cx, |v, vcx, _| v.scape.made_mut().map(|s| s.changes(vcx, &applied)));
        self.with_views(cx, |v, vcx, _| v.metro.made_mut().map(|m| m.changes(vcx, &applied)));
        self.with_views(cx, |v, vcx, cx| v.fps.made_mut().map(|f| f.changes(vcx, &applied, cx)));
        self.with_views(cx, |v, vcx, cx| v.plat.made_mut().map(|p| p.changes(vcx, &applied, cx)));
        let changed = !applied.added.is_empty() || !applied.removed.is_empty() || !applied.updated.is_empty();
        self.with_views(cx, |v, _, _| v.space.made_mut().map(|s| s.changes(changed)));
        self.with_views(cx, |v, _, _| v.calendar.made_mut().map(|c| c.changes(changed)));
        self.with_views(cx, |v, vcx, _| v.library.made_mut().map(|l| l.changes(vcx, &applied.updated)));
        self.rebuild_view();
        self.read_item_tags(applied.added.iter().chain(&applied.updated).copied());
        if !applied.added.is_empty() && !Shared::get(cx).settings().folder_colors.is_empty() {
            self.update_colors(cx);
        }
        // Many deleted items waste memory in the arena: compact with a full read.
        if self.removed > 1024 && self.removed > self.core.listing.len() / 2 {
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
    /// Returns whether it took over a read started ahead at program start ([`super::prefetch`]).
    pub(super) fn start_loading(&mut self, keep: bool) -> bool {
        if keep && self.loader.is_some() && !self.reloading {
            // A first load is still streaming: it will show the current state anyway.
            return false;
        }
        if !keep {
            self.take_listing();
            self.reset_names();
            self.order.clear();
            self.core.view_mut().clear();
            self.core.sel.reset(0);
            self.core.load_generation += 1;
        }
        self.reloading = keep;
        self.error = None;
        self.message = None;
        if !keep {
            // A reload keeps a rename and a press or rubber band in progress (`follow_items` when it is done).
            self.rename = None;
            self.core.pointer = Default::default();
            self.colors = FolderColorMap::default();
        }
        let ahead = match keep {
            true => None,
            false => super::prefetch::take(
                self.core.folder(),
                filemar_platform::current().path_case(),
                self.core.wake.clone(),
            ),
        };
        let took = ahead.is_some();
        self.loader = Some(ahead.unwrap_or_else(|| {
            let reader = filemar_platform::current().dir_reader();
            Loader::start(
                self.core.place().clone(),
                reader,
                self.core.wake.clone(),
                keep.then_some((self.core.sort, self.folders)),
            )
        }));
        took
    }

    /// Free space of the folder's volume for the status bar (may block on network paths: worker thread).
    fn fetch_disk_space(&self) {
        if self.is_remote() {
            return; // servers do not tell (SFTP's statvfs is an OpenSSH extension; not worth a round trip)
        }
        let (platform, folder, send) = (filemar_platform::current(), self.core.folder().to_path_buf(), self.sender());
        // Only a folder on this computer lies on a volume the system can measure.
        let local = self.core.place().local_folder().cloned();
        let _ = std::thread::Builder::new().name("disk-space".into()).spawn(move || {
            let space = local.and_then(|local| platform.places().disk_space(&local));
            send(Async::Disk(folder, space));
        });
    }
}

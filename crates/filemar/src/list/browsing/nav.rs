//! Navigation and (re)loading of the list, and the cache of recently shown folders: leaving a folder keeps its
//! items, order, selection and scroll position; coming back (back, forward, up) shows them at once and re-reads the
//! folder in the background, replacing the items only when the new listing is complete.

use super::state::Snapshot;
use crate::list::colors::FolderColorMap;
use crate::list::geom::V2;
use crate::list::loader::Loader;
use crate::list::receive::Async;
use crate::list::{FileList, ListEvent};
use crate::shared::Shared;
use crate::watch::{Changed, FolderWatch, Listener};
use filemar_fs::listing::Change;
use gpui::Context;
use std::path::PathBuf;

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
        if self.finding.take_results().is_some() {
            // Search results are not cached (the folder's own items already are).
            self.core.set_folder(PathBuf::new());
        }
        self.finding.restore_scope();
        self.finding.reset();
        // Browsing elsewhere lets the books selected below the folder go.
        if !filemar_platform::current().path_case().same_path(self.core.folder(), &folder) {
            self.deep_clear();
        }
        // An unloaded list stops being so with the rest of the browsing state below (`leave`).
        let unloaded = self.browsing.is_unloaded();
        self.core.viewport_mut().scroll_mut().after_load = None;
        // An unloaded list has no listing to keep: stashed empty, Back would show a blank list instead of reading.
        if !unloaded {
            self.stash();
        }
        // A selection that was not stashed (still loading, an error) names items of the folder being left: a view
        // entered with the next folder's look must not read it.
        *self.core.sel_mut() = Default::default();
        // Not stashed (still loading, an error): the result and the paths go now.
        drop(self.annotations.compared_mut().take());
        drop(self.annotations.virtual_items_mut().take_paths());
        // A read of the folder shown so far (a first load the stash skipped, or a reload) belongs to that folder:
        // dropping it cancels it, so none of its batches reach the next folder's items.
        self.browsing.leave();
        let case = filemar_platform::current().path_case();
        self.annotations.places_mut().leave();
        self.rename = None;
        if let Some(snapshot) = self.browsing.take_cached(&folder, case) {
            self.core.set_folder(snapshot.folder);
            self.load_look(cx);
            self.set_listing(snapshot.listing);
            self.core.content_mut().reset_names();
            *self.core.shown_mut().order_mut() = snapshot.order;
            *self.core.sel_mut() = snapshot.sel;
            self.browsing.set_disk(snapshot.disk);
            *self.annotations.compared_mut() = snapshot.compared;
            self.annotations.virtual_items_mut().set_paths(snapshot.tagged);
            self.core.viewport_mut().scroll_mut().reset_to = Some(snapshot.scroll);
            if snapshot.sort != self.core.shown().sort() || snapshot.folders != self.core.shown().folders() {
                self.resort();
            } else {
                self.rebuild_view();
            }
            self.update_colors(cx);
            self.core.content_mut().new_load();
            self.refresh(cx);
        } else {
            self.core.set_folder(folder);
            self.load_look(cx);
            self.browsing.set_disk(None);
            self.core.viewport_mut().scroll_mut().reset_to = Some(V2::ZERO);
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
    pub(in crate::list) fn watch_folder(&self, cx: &mut Context<Self>) {
        let listener = Listener::new(cx.entity().downgrade(), Self::folder_changed);
        FolderWatch::show(listener, self.plain_folder(), cx);
    }

    /// Moves the shown folder into the cache (only a complete listing is worth keeping).
    pub(in crate::list) fn stash(&mut self) {
        let b = &self.browsing;
        if self.core.folder().as_os_str().is_empty() || b.is_reading() || b.error().is_some() {
            return;
        }
        let listing = self.take_listing();
        let compared = self.annotations.compared_mut().take();
        let snapshot = Snapshot {
            folder: self.core.take_folder(),
            listing,
            order: std::mem::take(self.core.shown_mut().order_mut()),
            sort: self.core.shown().sort(),
            folders: self.core.shown().folders(),
            sel: std::mem::take(self.core.sel_mut()),
            scroll: self.core.viewport().scroll().offset,
            disk: self.browsing.disk(),
            compared,
            tagged: self.annotations.virtual_items_mut().take_paths(),
            stashed: std::time::Instant::now(),
        };
        self.browsing.keep(snapshot);
        self.core.shown_mut().view_mut().clear();
        self.core.content_mut().reset_names();
    }

    /// Reads the folder again, keeping the items on screen, the selection and the scroll position.
    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.browsing.is_unloaded() {
            // Read when shown (`reload_if_stale`).
            return;
        }
        if self.in_saved_search() {
            self.open_saved_search(cx);
            cx.notify();
            return;
        }
        if let Some(r) = self.finding.results() {
            let (scope, query) = (r.scope(), r.query().to_owned());
            self.run_search(scope, &query);
            cx.notify();
            return;
        }
        let names: Vec<String> = self
            .core
            .sel()
            .in_order(self.core.shown().view())
            .map(|i| self.core.listing().name(i).to_owned())
            .collect();
        self.start_loading(true);
        self.with_views(cx, |v, _, _| v.metro.made_mut().map(|m| m.refreshed()));
        self.with_views(cx, |v, _, _| v.space.made_mut().map(|s| s.refreshed()));
        // A state not made yet has no scan to tell apart from a refreshed one.
        self.with_views(cx, |v, _, _| v.calendar.made_mut().map(|c| c.refreshed()));
        self.with_views(cx, |v, _, _| v.library.made_mut().map(|l| l.refreshed()));
        self.with_views(cx, |v, _, _| v.timeline.made_mut().map(|t| t.refreshed()));
        self.browsing.reselect(names);
        cx.notify();
    }

    /// The watcher saw changes in the folder: the changed entries are read on a worker and merged in
    /// ([`Self::apply_changes`]). A folder still loading, or a whole-folder change, reloads instead – a list that is
    /// not shown reloads when it is shown again.
    pub(crate) fn folder_changed(&mut self, changed: Changed, cx: &mut Context<Self>) {
        if self.finding.in_search() || self.browsing.is_unloaded() {
            return; // the results stay as found; an unloaded list reads the folder when shown
        }
        let names = match changed {
            Changed::Entries(names) if !self.browsing.is_reading() && self.browsing.error().is_none() => names,
            _ => {
                self.browsing.mark_stale();
                cx.notify();
                return;
            }
        };
        let (reader, folder, send) =
            (filemar_platform::current().dir_reader(), self.core.folder().to_path_buf(), self.sender());
        let _ = crate::worker::start("watch-stat", move || {
            let mut changes = Vec::with_capacity(names.len());
            reader.stat_names(&folder, &names, &mut |name, meta| changes.push(Change { name: name.to_owned(), meta }));
            send(Async::Changes(folder, changes));
        });
    }

    /// Merges watcher changes into the shown items: no re-read, no full sort; selection and scroll stay.
    pub(in crate::list) fn apply_changes(&mut self, changes: &[Change], cx: &mut Context<Self>) {
        if self.finding.in_search() {
            // Read before a search started: the shown items are search hits now, which need a folder per item and
            // are kept up to date by the search itself.
            return;
        }
        if self.browsing.is_reading() {
            // A read in progress may or may not contain the changes: read once more afterwards.
            self.browsing.mark_stale();
            return;
        }
        let p = self.core.parts();
        let (sort, folders) = (p.shown.sort(), p.shown.folders());
        let applied = p.content.apply_changes(p.shown.order_mut(), sort, folders, changes);
        let len = self.core.listing().len();
        self.core.sel_mut().resize(len);
        for &i in applied.added.iter().filter(|&&i| self.core.listing().item(i).is_dir()) {
            crate::archive::note_folder(self.core.folder(), self.core.listing().os_name(i));
        }
        for &i in &applied.removed {
            self.core.sel_mut().set(i, false);
            if self.core.sel().cursor() == Some(i) {
                self.core.sel_mut().set_cursor(None);
            }
            if self.core.sel().anchor() == Some(i) {
                self.core.sel_mut().set_anchor(None);
            }
        }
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
        if self.core.content().wastes_arena() {
            self.refresh(cx);
        }
    }

    /// Called when the list is painted: reloads a folder that changed while it could not be merged.
    pub(in crate::list) fn reload_if_stale(&mut self, cx: &mut Context<Self>) {
        if self.browsing.is_stale() && !self.browsing.is_reading() && !self.reload_unloaded() {
            self.browsing.take_stale();
            self.refresh(cx);
        }
    }

    /// Starts reading the folder; `keep` leaves the current items on screen until the new listing is complete.
    /// Returns whether it took over a read started ahead at program start ([`crate::list::prefetch`]).
    pub(in crate::list) fn start_loading(&mut self, keep: bool) -> bool {
        if keep && self.browsing.is_reading() && !self.browsing.is_reloading() {
            // A first load is still streaming: it will show the current state anyway.
            return false;
        }
        if !keep {
            self.take_listing();
            self.core.content_mut().reset_names();
            self.core.shown_mut().order_mut().clear();
            self.core.shown_mut().view_mut().clear();
            self.core.sel_mut().reset(0);
            self.core.content_mut().new_load();
            // A reload keeps a rename (`follow_rename` when it is done), a press (found again by name) and a rubber
            // band in progress.
            self.rename = None;
            *self.core.pointer_mut() = Default::default();
            self.colors = FolderColorMap::default();
        }
        let ahead = match keep {
            true => None,
            false => crate::list::prefetch::take(
                self.core.folder(),
                filemar_platform::current().path_case(),
                self.core.link().wake(),
            ),
        };
        let took = ahead.is_some();
        let loader = ahead.unwrap_or_else(|| {
            let reader = filemar_platform::current().dir_reader();
            Loader::start(
                self.core.place().clone(),
                reader,
                self.core.link().wake(),
                keep.then_some((self.core.shown().sort(), self.core.shown().folders())),
            )
        });
        self.browsing.start(loader, keep);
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
        let _ = crate::worker::start("disk-space", move || {
            let space = local.and_then(|local| platform.places().disk_space(&local));
            send(Async::Disk(folder, space));
        });
    }
}

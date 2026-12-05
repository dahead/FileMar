//! Navigation and (re)loading of the list, and the cache of recently shown folders: leaving a folder keeps its
//! items, order, selection and scroll position; coming back (back, forward, up) shows them at once and re-reads the
//! folder in the background, replacing the items only when the new listing is complete.

use super::state::{CoreStash, Snapshot};
use crate::app_state::lanes::{StatSend, StatTask, WorkerLanes, log_failed};
use crate::app_state::settings_store::SettingsStore;
use crate::list::loader::Loader;
use crate::list::receive::Async;
use crate::list::view_states::ViewStates;
use crate::list::{Cleared, FileList, Lifecycle, ListEvent};
use crate::watch::{Changed, FolderWatch, Listener};
use filemar_fs::listing::Change;
use filemar_fs::path::PlaceText;
use filemar_ui_base::geom::V2;
use filemar_ui_base::worker::LaneJob;
use filemar_view::view_roles::ListChange;
use gpui::{App, Context};
use std::path::PathBuf;

impl FileList {
    /// Shows `folder` (from the cache at once, else read in the background) and records the navigation for the
    /// tab's history ([`ListEvent::Navigated`]).
    pub(in crate::list) fn navigate(&mut self, views: &mut ViewStates, folder: PathBuf, cx: &mut Context<Self>) {
        let from = self.core.folder().to_path_buf();
        self.show_folder(views, folder, cx);
        if !from.as_os_str().is_empty() {
            cx.emit(ListEvent::Navigated { from, to: self.core.folder().to_path_buf() });
        }
    }

    /// Shows `folder` without recording it in the history (back / forward, first show).
    pub(in crate::list) fn show_folder(&mut self, views: &mut ViewStates, folder: PathBuf, cx: &mut Context<Self>) {
        filemar_ui_base::trace::begin("show folder");
        // While the landscape still shows the folder being left: where its camera flies from.
        self.broadcast(views, ListChange::Leaving(&folder), cx);
        if self.finding.in_search() {
            // Search results are not cached (the folder's own items already are): no stash below.
            self.core.set_folder(PlaceText::default());
        }
        // Browsing elsewhere lets the books selected below the folder go.
        if !filemar_platform::current().path_case().same_path(self.core.folder(), &folder) {
            self.deep_clear();
        }
        // An unloaded list stops being so with the rest of the browsing state below (`Lifecycle::FolderLeft`).
        let unloaded = self.browsing.is_unloaded();
        self.core.viewport_mut().scroll_mut().after_load = None;
        // An unloaded list has no listing to keep: stashed empty, Back would show a blank list instead of reading.
        if !unloaded {
            self.stash();
        }
        // A selection that was not stashed (still loading, an error) names items of the folder being left: a view
        // entered with the next folder's look must not read it.
        *self.core.sel_mut() = Default::default();
        // After the stash, which keeps the compare result and the tag paths of a complete listing. A read of the folder
        // shown so far (a first load the stash skipped, or a reload) belongs to that folder: it stops here, so none of
        // its batches reach the next folder's items.
        self.lifecycle(Lifecycle::FolderLeft);
        let case = filemar_platform::current().path_case();
        if let Some(Snapshot { core, annotations, .. }) = self.browsing.take_cached(&folder, case) {
            self.core.set_folder(crate::archive::place(core.folder));
            self.load_look(views, cx);
            self.set_listing(core.listing);
            self.core.content_mut().reset_names();
            *self.core.shown_mut().order_mut() = core.order;
            *self.core.sel_mut() = core.sel;
            // Before the view is built: it groups by tag and needs the real paths.
            self.annotations.restore(annotations);
            self.core.viewport_mut().scroll_mut().reset_to = Some(core.scroll);
            if core.sort != self.core.shown().sort() || core.folders != self.core.shown().folders() {
                self.resort();
            } else {
                self.rebuild_view();
            }
            self.update_colors(cx);
            self.core.content_mut().new_load();
            self.refresh(cx);
        } else {
            self.core.set_folder(crate::archive::place(folder));
            self.load_look(views, cx);
            self.browsing.set_disk(None);
            self.core.viewport_mut().scroll_mut().reset_to = Some(V2::ZERO);
            if self.core.place().kind() == filemar_fs::path::PlaceKind::Search {
                // A saved search's view is searched again whenever it is shown.
                self.open_saved_search(cx);
            } else {
                if self.start_loading(false, cx) {
                    // Read ahead at start: what has arrived goes into the first frame.
                    self.receive(views, cx);
                }
                self.fetch_disk_space(cx);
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
        let core = CoreStash {
            listing: self.take_listing(),
            folder: self.core.take_folder(),
            order: std::mem::take(self.core.shown_mut().order_mut()),
            sort: self.core.shown().sort(),
            folders: self.core.shown().folders(),
            sel: std::mem::take(self.core.sel_mut()),
            scroll: self.core.viewport().scroll().offset,
        };
        self.browsing.keep(core, self.annotations.stash());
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
        self.start_loading(true, cx);
        filemar_ui_base::trace::begin("refresh");
        // The views compare it with the one their scans were made for.
        self.core.content_mut().new_refresh();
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
        // Only a folder on this computer is watched.
        let Some(folder) = self.core.place().local_folder().cloned() else { return };
        let (reader, send) = (filemar_platform::current().dir_reader(), self.sender());
        let send: StatSend = Box::new(move |folder, changes| send(Async::Changes(folder, changes)));
        // Per drive and folder: names that change while a stat waits for its drive are read with it.
        let lane = (WorkerLanes::drive(&folder, cx), folder.to_path_buf());
        let task = StatTask { folder, names, reader, sends: vec![(cx.entity_id(), send)] };
        log_failed("watch-stat", WorkerLanes::get(cx).stat.submit(lane, task));
    }

    /// Merges watcher changes into the shown items: no re-read, no full sort; selection and scroll stay.
    pub(in crate::list) fn apply_changes(
        &mut self,
        views: &mut ViewStates,
        changes: &[Change],
        cx: &mut Context<Self>,
    ) {
        let _span = filemar_ui_base::trace::span_n("watcher batch", changes.len());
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
        let learned = SettingsStore::read(cx).list.max_learned_folders;
        for &i in applied.added.iter().filter(|&&i| self.core.listing().item(i).is_dir()) {
            crate::archive::note_folder(self.core.folder(), self.core.listing().os_name(i), learned);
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
        // Before the view changes: the views still know where the gone items stood.
        self.broadcast(views, ListChange::Applied(&applied), cx);
        self.rebuild_view();
        self.read_item_tags(applied.added.iter().chain(&applied.updated).copied());
        if !applied.added.is_empty() && !SettingsStore::read(cx).list.folder_colors.is_empty() {
            self.update_colors(cx);
        }
        // Many deleted items waste memory in the arena: compact with a full read.
        if self.core.content().wastes_arena() {
            self.refresh(cx);
        }
    }

    /// Called when the list is painted: reloads a folder that changed while it could not be merged.
    pub(in crate::list) fn reload_if_stale(&mut self, cx: &mut Context<Self>) {
        if self.browsing.is_stale() && !self.browsing.is_reading() && !self.reload_unloaded(cx) {
            self.browsing.take_stale();
            self.refresh(cx);
        }
    }

    /// Starts reading the folder; `keep` leaves the current items on screen until the new listing is complete.
    /// Returns whether it took over a read started ahead at program start ([`crate::list::prefetch`]).
    pub(in crate::list) fn start_loading(&mut self, keep: bool, cx: &mut Context<Self>) -> bool {
        if keep && self.browsing.is_reading() && !self.browsing.is_reloading() {
            // A first load is still streaming: it will show the current state anyway.
            return false;
        }
        if !keep {
            // A reload keeps a rename (followed by name when it is done), a press (found again by name) and a rubber
            // band in progress; a read from scratch does not.
            self.clear_items(Cleared::Read);
            self.core.content_mut().new_load();
            *self.core.pointer_mut() = Default::default();
        }
        let ahead = match keep {
            true => None,
            false => crate::list::prefetch::take(
                self.core.folder(),
                filemar_platform::current().path_case(),
                self.link.wake(),
            ),
        };
        let took = ahead.is_some();
        let list = &SettingsStore::read(cx).list;
        let (learned, patience) = (list.max_learned_folders, list.drive_timeout_secs.get());
        let mut loader = ahead.unwrap_or_else(|| {
            let reader = filemar_platform::current().dir_reader();
            // One read at a time per drive and list: a drive that hangs gets no further threads.
            let lane = (WorkerLanes::drive(self.core.folder(), cx), cx.entity_id());
            let lanes = WorkerLanes::get(cx).list.clone();
            Loader::start(
                self.core.place().clone(),
                reader,
                self.link.wake(),
                keep.then_some((self.core.shown().sort(), self.core.shown().folders())),
                learned,
                move |job| lanes.submit(lane, job),
            )
        });
        loader.set_patience(patience);
        self.browsing.start(loader, keep);
        // Paints the list once the patience is over: a read that is still silent then says its drive does not answer.
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(patience).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
        took
    }

    /// Free space of the folder's volume for the status bar (may block on network paths: worker thread).
    fn fetch_disk_space(&self, cx: &App) {
        if self.place_kind().is_remote() {
            return; // servers do not tell (SFTP's statvfs is an OpenSSH extension; not worth a round trip)
        }
        let (platform, folder, send) = (filemar_platform::current(), self.core.folder().to_path_buf(), self.sender());
        // Only a folder on this computer lies on a volume the system can measure.
        let local = self.core.place().local_folder().cloned();
        // The newest request of a drive wins: an older one waiting behind a slow answer is worthless.
        let drive = WorkerLanes::drive(&folder, cx);
        let job: LaneJob = Box::new(move || {
            let space = local.and_then(|local| platform.places().disk_space(&local));
            send(Async::Browsing(super::BrowsingMsg::Disk(folder, space)));
        });
        log_failed("disk-space", WorkerLanes::get(cx).disk.submit(drive, job));
    }
}

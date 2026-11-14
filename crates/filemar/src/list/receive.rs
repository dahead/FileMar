//! Results of the list's background work: streamed folder batches from the [`Loader`], search hits, and the small
//! jobs (opening files, renaming, disk space, watcher changes, folder sizes). Every worker sends its
//! result and calls the list's wake function; the list's foreground task then calls [`FileList::receive`].

use super::loader::{Loader, Msg};
use super::{FileList, ListEvent, SORT_EACH_BATCH};
use filemar_core::listing::changes::Change;
use filemar_core::listing::sort;
use filemar_core::undo::UndoEntry;
use filemar_platform::DiskSpace;
use gpui::{ClipboardItem, Context};
use std::path::PathBuf;

/// Results of background work started by the list.
pub(super) enum Async {
    Error(String),
    /// Read the folder again (the trash after restoring or deleting items).
    Reload,
    /// Show `folder` with the item `name` selected (a link's target).
    ShowItem(PathBuf, String),
    /// An opened shortcut points to this folder: show it (`true`: in a new tab, several files were opened).
    OpenFolder(PathBuf, bool),
    /// Text for the clipboard (hashes), with the message for the status bar (`error`: shown as an error).
    Copy {
        text: String,
        message: String,
        error: bool,
    },
    /// A message for the status bar.
    Status(String),
    /// A worker made progress: draw again (a task card's bar).
    Wake,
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
}

impl FileList {
    /// Sends `result` to the list from a worker thread.
    pub(super) fn sender(&self) -> impl Fn(Async) + Send + 'static {
        let (tx, wake) = (self.async_tx.clone(), self.wake.clone());
        move |result| {
            if tx.send(result).is_ok() {
                wake();
            }
        }
    }

    /// Takes everything the workers delivered.
    pub(super) fn receive(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        while let Ok(msg) = self.async_rx.try_recv() {
            changed = true;
            self.receive_async(msg, cx);
        }
        changed |= self.receive_search();
        changed |= self.receive_listing(cx);
        if changed {
            cx.notify();
        }
    }

    fn receive_async(&mut self, msg: Async, cx: &mut Context<Self>) {
        match msg {
            Async::Error(e) => self.message = Some((e, true)),
            Async::Reload => self.refresh(cx),
            Async::OpenFolder(folder, true) => cx.emit(ListEvent::OpenInNewTab(folder)),
            Async::OpenFolder(folder, false) => self.navigate(folder, cx),
            Async::ShowItem(folder, name) => {
                self.navigate(folder, cx);
                self.reselect = Some(vec![name]);
            }
            Async::Copy { text, message, error } => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.message = Some((message, error));
            }
            Async::Status(message) => self.message = Some((message, false)),
            // The list may be in a background tab: its window draws the job's card all the same.
            Async::Wake => cx.refresh_windows(),
            Async::Renamed { folder, old, new } => {
                if !self.rename_in_results(&folder, &old, &new) && !self.rename_in_plugin_folder(&folder, &old, &new) {
                    self.refresh(cx);
                    self.reselect = Some(vec![new.clone()]);
                }
                cx.emit(ListEvent::Undo(UndoEntry::Rename { folder, pairs: vec![(old, new)] }));
            }
            Async::Created(name) => {
                self.refresh(cx);
                let path = self.folder.join(&name);
                self.reselect = Some(vec![name]);
                self.rename_after_reselect = true;
                cx.emit(ListEvent::Undo(UndoEntry::Created { paths: vec![path] }));
            }
            Async::Disk(folder, space) if folder == self.folder => self.disk = space,
            Async::Disk(..) => {}
            Async::Changes(folder, changes) if folder == self.folder => {
                self.apply_changes(&changes, cx);
                let changed = || super::plugin_view::Changed::of(changes.iter().map(|c| c.name.as_os_str()));
                self.notify_plugins(super::plugin_view::FOLDER_CHANGED, changed, cx);
            }
            Async::Changes(..) => {}
            Async::ResultsGone(generation, gone) => self.remove_results(generation, &gone),
            Async::FolderSize(generation, item, bytes) => self.set_folder_size(generation, item, bytes),
        }
    }

    /// Takes streamed batches of the folder read; returns whether anything changed.
    fn receive_listing(&mut self, cx: &mut Context<Self>) -> bool {
        let mut changed = false;
        let mut done = None;
        while let Some(msg) = self.loader.as_ref().and_then(Loader::poll) {
            match msg {
                Msg::Batch(batch) => {
                    self.take_plugin_listed(false);
                    let start = self.listing.len() as u32;
                    self.listing.append(batch);
                    self.reset_names();
                    self.order.extend(start..self.listing.len() as u32);
                    self.sel.resize(self.listing.len());
                    changed = true;
                }
                Msg::Complete { listing, order, sort } => {
                    self.take_plugin_listed(true);
                    let old = std::mem::replace(&mut self.listing, listing);
                    // The worker sorted without the calculated folder sizes.
                    let sizes = self.carry_folder_sizes(&old);
                    self.follow_items(&old);
                    self.reset_names();
                    self.order = order;
                    self.sel.reset(self.listing.len());
                    if sort != self.sort || (sizes && self.sort.key == sort::SortKey::Size) {
                        sort::sort_indices(&self.listing, &mut self.order, self.sort);
                    }
                    self.rebuild_view();
                    changed = true;
                }
                Msg::Labels(labels) => self.labels = labels,
                Msg::Trash(entries) => self.trash = entries,
                // Applied together with the listing it belongs to (a reload keeps the old items until then).
                Msg::Level(batch) => {
                    // The level is described now: the defaults of its profile apply before its entries show.
                    let described = batch.head.is_some();
                    self.queue_level(batch);
                    if described {
                        self.apply_level_defaults(cx);
                    }
                }
                Msg::Progress(progress) => {
                    self.vfolder.progress = Some(progress);
                    changed = true;
                }
                Msg::Done(result) => {
                    done = Some(result);
                    break;
                }
            }
        }
        if let Some(result) = done {
            self.take_plugin_listed(false);
            self.loader = None;
            self.vfolder.progress = None;
            self.apply_level_defaults(cx);
            super::budget::check(cx);
            match result {
                // A read that fails while items are shown keeps them; its error goes to the status bar.
                Err(e) if !self.listing.is_empty() => self.message = Some((e, true)),
                result => self.error = result.err(),
            }
            if crate::archive::looks_archived(&self.folder) && self.search.is_none() {
                // The read found out whether `backup.zip` is an archive or a real folder (watched then).
                self.watch_folder(cx);
            }
            if !std::mem::take(&mut self.reloading) || self.error.is_some() {
                self.resort();
            }
            self.update_colors(cx);
            if let Some(to) = self.scroll.after_load.take() {
                self.scroll.reset_to = Some(to);
            }
            self.apply_reselect(cx);
            self.apply_plugin_reselect();
            self.answer_pending_selects(cx);
            if std::mem::take(&mut self.stale) {
                // Changes arrived during the read: read once more (keeps the items on screen).
                self.refresh(cx);
            }
            return true;
        }
        if changed {
            if self.listing.len() <= SORT_EACH_BATCH {
                self.resort();
            } else {
                self.rebuild_view();
            }
        }
        changed
    }
}

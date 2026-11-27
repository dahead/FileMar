//! Results of the list's background work: streamed folder batches from the [`Loader`], search hits, and the small
//! jobs (opening files, renaming, disk space, watcher changes, folder sizes). Every worker sends its result and
//! calls the list's wake function; the list's foreground task then calls [`FileList::receive`].

use super::loader::{Loader, Msg};
use super::{FileList, ListEvent, SORT_EACH_BATCH};
use filemar_core::listing::changes::Change;
use filemar_core::listing::sort;
use filemar_core::undo::UndoEntry;
use filemar_platform::DiskSpace;
use gpui::Context;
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
    Renamed {
        folder: PathBuf,
        old: String,
        new: String,
    },
    /// A new folder or file was created at this path (it is selected and renamed next, while its folder is shown).
    Created(PathBuf),
    Disk(PathBuf, Option<DiskSpace>),
    /// Watcher changes of the folder, with the entries' metadata read on a worker.
    Changes(PathBuf, Vec<Change>),
    /// Search hits (of this load generation) that no longer exist.
    ResultsGone(u64, Vec<u32>),
    /// Media facts of items (what the indices mean, (item, facts)).
    Media(super::media::MediaKey, Vec<(u32, filemar_core::media::MediaInfo)>),
    /// Total size of a folder item.
    FolderSize(super::folder_sizes::FolderSize),
    /// The landscape's subfolder scan (load generation, tree, the FSN view's tags of its nodes).
    Scape(u64, std::sync::Arc<filemar_core::scape::scan::Tree>, super::scape::NodeTags),
    /// The landscape's parent folder (load generation, hinterland).
    ScapeBehind(u64, std::sync::Arc<filemar_core::scape::behind::Hinterland>),
    /// The timeline's folder scan (load generation and refresh, tree, the folder items of its top nodes).
    Timeline((u64, u64), std::sync::Arc<filemar_core::scape::scan::Tree>, Vec<std::ffi::OsString>),
    /// The metro map's folder scan (the top folder it is for, tree, the tags of its folders).
    Metro(PathBuf, std::sync::Arc<filemar_core::scape::scan::Tree>, super::scape::NodeTags),
    /// The first-person view's entry counts of the folder's subfolders (load generation, tree, folder names).
    Fps(u64, std::sync::Arc<filemar_core::scape::scan::Tree>, Vec<std::ffi::OsString>),
    /// What the platformer view's worker found out about the folder (load generation, findings).
    Plat(u64, Box<super::plat::PlatFound>),
    /// The platformer view checked files to throw away (whether the trash takes them, how many and how large).
    PlatTrash(Box<super::plat::PlatTrashChecked>),
    /// A message of the space views' scan (which scan, progress or tree).
    Space(u64, super::space::SpaceMsg),
    /// A message of the calendar's scan (which scan, progress, table or the selected days' files).
    Calendar(u64, super::calendar::CalendarMsg),
    /// A message of the library's shelf reading (which reading, the shelf read).
    Library(u64, super::library::LibraryMsg),
    /// Items selected below the shown folder that are gone.
    DeepGone(Vec<std::path::PathBuf>),
    /// Tags read for items.
    Tags(super::tags::TagRead),
    /// The local copy (first) of an opened server file (second) was saved with changes.
    RemoteEdited(PathBuf, PathBuf),
    /// A checksum of file `.1` from the compare view's checksum computation `.0`.
    Checksum(u64, usize, String),
}

impl FileList {
    /// Sends `result` to the list from a worker thread.
    /// Tells the window (through the list) about saved changes of opened server files.
    pub fn remote_edit_notify(&self) -> crate::remote_files::Notify {
        let (tx, wake) = (std::sync::Mutex::new(self.async_tx.clone()), self.wake.clone());
        std::sync::Arc::new(move |local, remote| {
            let sent = tx.lock().unwrap_or_else(|e| e.into_inner()).send(Async::RemoteEdited(local, remote)).is_ok();
            if sent {
                wake();
            }
            sent
        })
    }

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
            Async::Renamed { folder, old, new } => {
                // The list may show another folder by now: reselect only in the folder of the rename.
                if !self.rename_in_results(&folder, &old, &new) && folder == self.folder {
                    self.refresh(cx);
                    self.reselect = Some(vec![new.clone()]);
                }
                // Nothing on a server can be undone (the undo steps work on this computer's files).
                if !filemar_core::remote::is_remote(&folder) {
                    cx.emit(ListEvent::Undo(UndoEntry::Rename { folder, pairs: vec![(old.into(), new.into())] }));
                }
            }
            Async::RemoteEdited(local, remote) => cx.emit(ListEvent::RemoteEdited { local, remote }),
            Async::Created(path) => {
                // The undo entry names the item that was made; select and rename it only while its folder is shown.
                if path.parent() == Some(self.folder.as_path()) {
                    self.refresh(cx);
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    self.reselect = Some(vec![name]);
                    self.rename_after_reselect = true;
                }
                if !filemar_core::remote::is_remote(&path) {
                    cx.emit(ListEvent::Undo(UndoEntry::Created { paths: vec![path] }));
                }
            }
            Async::Disk(folder, space) if folder == self.folder => self.disk = space,
            Async::Disk(..) => {}
            Async::Changes(folder, changes) if folder == self.folder => {
                self.apply_changes(&changes, cx);
            }
            Async::Changes(..) => {}
            Async::ResultsGone(generation, gone) => self.remove_results(generation, &gone),
            Async::FolderSize(size) => self.set_folder_size(size),
            Async::Media(key, read) => self.set_media(key, read),
            Async::Scape(generation, tree, tags) => self.set_scape_tree(generation, tree, tags),
            Async::ScapeBehind(generation, behind) => self.set_scape_behind(generation, behind),
            Async::Timeline(key, tree, names) => self.set_timeline_folders(key, tree, names),
            Async::Metro(anchor, tree, tags) => self.set_metro_tree(anchor, tree, tags),
            Async::Fps(generation, tree, names) => self.set_fps_counts(generation, tree, names),
            Async::Plat(generation, found) => self.set_plat_found(generation, *found),
            Async::PlatTrash(checked) => self.plat_trash_checked(*checked, cx),
            Async::Space(id, msg) => self.set_space(id, msg),
            Async::Calendar(id, msg) => self.set_calendar(id, msg),
            Async::Library(id, msg) => self.set_library(id, msg),
            Async::DeepGone(gone) => self.set_deep_gone(&gone),
            Async::Tags(read) => self.receive_tags(read, cx),
            Async::Checksum(run, i, value) => self.set_checksum(run, i, value),
        }
    }

    /// Takes streamed batches of the folder read; returns whether anything changed.
    fn receive_listing(&mut self, cx: &mut Context<Self>) -> bool {
        let mut changed = false;
        let mut done = None;
        while let Some(msg) = self.loader.as_ref().and_then(Loader::poll) {
            match msg {
                Msg::Batch(batch) => {
                    // static FIRST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
                    // crate::trace::mark_once(&FIRST, "first rows received");
                    let start = self.listing.len() as u32;
                    self.listing_mut().append(batch);
                    self.reset_names();
                    self.order.extend(start..self.listing.len() as u32);
                    self.sel.resize(self.listing.len());
                    changed = true;
                }
                Msg::Complete { listing, order, sort, folders } => {
                    let old = self.set_listing(std::sync::Arc::new(listing));
                    if let Some(paths) = self.loader.as_mut().and_then(Loader::take_paths) {
                        self.tagged = paths;
                    }
                    if let Some((result, shown)) = self.loader.as_mut().and_then(Loader::take_compared) {
                        self.set_compared(result, shown);
                    }
                    // The worker sorted without the calculated folder sizes.
                    let sizes = self.carry_folder_sizes(&old);
                    self.follow_items(&old);
                    self.reset_names();
                    self.order = order;
                    self.sel.reset(self.listing.len());
                    let resort = sort != self.sort || folders != self.folders;
                    if resort || (sizes && self.sort.key == sort::SortKey::Size) {
                        sort::sort_indices(&self.listing, &mut self.order, self.sort, self.folders);
                    }
                    self.rebuild_view();
                    changed = true;
                }
                Msg::Labels(labels) => self.labels = labels,
                Msg::Trash(entries) => self.trash = entries,
                // A re-read keeps the old items on screen until its listing comes: the paths wait for it.
                Msg::Tagged(paths) => match self.loader.as_mut().filter(|_| self.reloading) {
                    Some(loader) => loader.hold_paths(paths),
                    None => self.tagged = paths,
                },
                // Its indices are the re-read's items: they wait for its listing like the paths.
                Msg::Compared(result, shown) => match self.loader.as_mut().filter(|_| self.reloading) {
                    Some(loader) => loader.hold_compared(result, shown),
                    None => self.set_compared(result, shown),
                },
                Msg::NeedsLogin => cx.emit(ListEvent::NeedsLogin(self.folder.clone())),
                Msg::Done(result) => {
                    done = Some(result);
                    break;
                }
            }
        }
        if let Some(result) = done {
            // static READ: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            // crate::trace::mark_once(&READ, "first folder read");
            self.loader = None;
            super::budget::check(cx);
            self.error = result.err();
            if crate::archive::looks_archived(&self.folder) && self.search.is_none() {
                // The read found out whether `backup.zip` is an archive or a real folder (watched then).
                self.watch_folder(cx);
            }
            if !std::mem::take(&mut self.reloading) || self.error.is_some() {
                self.resort();
            }
            self.update_colors(cx);
            if self.error.is_none() {
                self.read_all_tags(cx);
            }
            if let Some(to) = self.scroll.after_load.take() {
                self.scroll.reset_to = Some(to);
            }
            self.apply_reselect(cx);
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

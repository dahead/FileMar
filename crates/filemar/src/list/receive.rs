//! Results of the list's background work: streamed folder batches from the folder's read (taken in
//! `browsing/read.rs`), search hits, and the small jobs (opening files, renaming, disk space, watcher changes, folder
//! sizes). Every worker sends its result and calls the list's wake function; the list's foreground task then calls
//! [`FileList::receive`].

use super::{FileList, ListEvent};
use filemar_core::undo::UndoEntry;
use filemar_fs::listing::Change;
use filemar_fs::listing::ItemIx;
use filemar_platform::DiskSpace;
use gpui::Context;
use std::path::PathBuf;

/// Results of background work started by the list.
pub(super) enum Async {
    Error(String),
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
    ResultsGone(super::core::IndexStamp, Vec<ItemIx>),
    /// Media facts of items (what the indices mean, (item, facts)).
    Media(super::core::IndexStamp, Vec<(ItemIx, filemar_fs::usage::MediaInfo)>),
    /// Total size of a folder item.
    FolderSize(super::annotations::FolderSize),
    /// The landscape's subfolder scan (load generation, tree, the FSN view's tags of its nodes).
    Scape(u64, std::sync::Arc<filemar_scenes::scape::Tree>, super::scape::NodeTags),
    /// The landscape's parent folder (load generation, hinterland).
    ScapeBehind(u64, std::sync::Arc<filemar_scenes::scape::Hinterland>),
    /// The timeline's folder scan (load generation and refresh, tree, the folder items of its top nodes).
    Timeline((u64, u64), std::sync::Arc<filemar_scenes::scape::Tree>, Vec<std::ffi::OsString>),
    /// The metro map's folder scan (its run, the top folder it is for, tree, the tags of its folders).
    Metro(u64, PathBuf, std::sync::Arc<filemar_scenes::scape::Tree>, super::scape::NodeTags),
    /// The first-person view's entry counts of the folder's subfolders (load generation, tree, folder names).
    Fps(u64, std::sync::Arc<filemar_scenes::scape::Tree>, Vec<std::ffi::OsString>),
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
    Tags(super::annotations::TagRead),
    /// The local copy (first) of an opened server file (second) was saved with changes.
    RemoteEdited(PathBuf, PathBuf),
    /// A checksum of file `.1` from the compare view's checksum computation `.0`.
    Checksum(u64, usize, String),
}

impl FileList {
    /// Tells the window (through the list) about saved changes of opened server files.
    pub(crate) fn remote_edit_notify(&self) -> crate::remote_files::Notify {
        self.core.link().remote_edit_notify()
    }

    /// Sends a result to the list from a worker thread.
    pub(super) fn sender(&self) -> impl Fn(Async) + Send + 'static {
        self.core.link().sender()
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
            Async::Error(e) => self.browsing.set_message(e, true),
            Async::OpenFolder(folder, true) => cx.emit(ListEvent::OpenInNewTab(folder)),
            Async::OpenFolder(folder, false) => self.navigate(folder, cx),
            Async::ShowItem(folder, name) => {
                self.navigate(folder, cx);
                self.browsing.reselect(vec![name]);
            }
            Async::Renamed { folder, old, new } => {
                // The list may show another folder by now: reselect only in the folder of the rename.
                if !self.rename_in_results(&folder, &old, &new) && folder == self.core.folder() {
                    self.refresh(cx);
                    self.browsing.reselect(vec![new.clone()]);
                }
                // Nothing on a server can be undone (the undo steps work on this computer's files).
                if !filemar_fs::server::is_remote(&folder) {
                    cx.emit(ListEvent::Undo(UndoEntry::Rename { folder, pairs: vec![(old.into(), new.into())] }));
                }
            }
            Async::RemoteEdited(local, remote) => cx.emit(ListEvent::RemoteEdited { local, remote }),
            Async::Created(path) => {
                // The undo entry names the item that was made; select and rename it only while its folder is shown.
                if path.parent() == Some(self.core.folder()) {
                    self.refresh(cx);
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    self.browsing.reselect(vec![name]);
                    self.rename.begin_after_reselect();
                }
                if !filemar_fs::server::is_remote(&path) {
                    cx.emit(ListEvent::Undo(UndoEntry::Created { paths: vec![path] }));
                }
            }
            Async::Disk(folder, space) if folder == self.core.folder() => self.browsing.set_disk(space),
            Async::Disk(..) => {}
            Async::Changes(folder, changes) if folder == self.core.folder() => {
                self.apply_changes(&changes, cx);
            }
            Async::Changes(..) => {}
            Async::ResultsGone(stamp, gone) => self.remove_results(stamp, &gone),
            Async::FolderSize(size) => self.set_folder_size(size),
            Async::Media(key, read) => {
                let now = self.core.content().index_stamp();
                self.annotations.facts_mut().set_media(key, now, self.core.listing(), read);
            }
            Async::Scape(generation, tree, tags) => {
                self.with_views(cx, |v, vcx, _| v.scape.set_tree(vcx, generation, tree, tags));
            }
            Async::ScapeBehind(generation, behind) => {
                self.with_views(cx, |v, vcx, _| v.scape.set_behind(vcx, generation, behind));
            }
            Async::Timeline(key, tree, names) => {
                self.with_views(cx, |v, vcx, _| v.timeline.set_folders(vcx, key, tree, names));
            }
            Async::Metro(run, anchor, tree, tags) => {
                self.with_views(cx, |v, _, _| v.metro.receive_tree(run, anchor, tree, tags))
            }
            Async::Fps(generation, tree, names) => {
                self.with_views(cx, |v, vcx, _| v.fps.set_counts(vcx, generation, tree, names));
            }
            Async::Plat(generation, found) => {
                self.with_views(cx, |v, vcx, _| v.plat.set_found(vcx, generation, *found))
            }
            Async::PlatTrash(checked) => self.with_views(cx, |v, _, cx| v.plat.trash_checked(*checked, cx)),
            Async::Space(id, msg) => self.with_views(cx, |v, vcx, _| v.space.receive(vcx, id, msg)),
            Async::Calendar(id, msg) => self.with_views(cx, |v, vcx, _| v.calendar.receive(vcx, id, msg)),
            Async::Library(id, msg) => self.with_views(cx, |v, vcx, _| v.library.receive(vcx, id, msg)),
            Async::DeepGone(gone) => self.set_deep_gone(&gone),
            Async::Tags(read) => self.receive_tags(read, cx),
            Async::Checksum(run, i, value) => self.annotations.compared_mut().set_checksum(run, i, value),
        }
    }
}

//! Results of the list's background work: streamed folder batches from the folder's read, search
//! hits, and the small jobs (opening files, renaming, disk space, watcher changes, folder
//! sizes). Every worker sends its result and calls the list's wake function; the list's foreground task then calls
//! [`FileList::receive`].

use super::{FileList, ListEvent};
use crate::app_state::office_store::OfficeStore;
use crate::list::view_states::ViewStates;
use filemar_core::undo::UndoEntry;
use filemar_fs::listing::Change;
use filemar_fs::listing::ItemIx;
use filemar_fs::path::{LocalPath, Place, RemotePath};
use filemar_fs::rename::Rename;
use filemar_ui_base::notice::Notice;
use filemar_view::view_cx::ViewEvent;
use gpui::Context;
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

/// Results of background work started by the list.
pub(super) enum Async {
    /// A result for the folder's showing alone (errors, free space).
    Browsing(super::browsing::BrowsingMsg),
    /// A result for the annotations alone (media facts, checksums).
    Annotations(super::annotations::AnnotationMsg),
    /// Show `folder` with the item `name` selected (a link's target).
    ShowItem(LocalPath, OsString),
    /// An opened shortcut points to this folder: show it.
    OpenFolder(LocalPath, Destination),
    Renamed {
        folder: PathBuf,
        old: OsString,
        new: OsString,
    },
    /// A new folder or file was created at this path (it is selected and renamed next, while its folder is shown).
    Created(PathBuf),
    /// Watcher changes of the folder, with the entries' metadata read on a worker.
    Changes(PathBuf, Vec<Change>),
    /// Search hits (of this load generation) that no longer exist.
    ResultsGone(filemar_view::core::IndexStamp, Vec<ItemIx>),
    /// Total size of a folder item.
    FolderSize(super::annotations::FolderSize),
    /// Items selected below the shown folder that are gone.
    DeepGone(Vec<std::path::PathBuf>),
    /// Tags read for items.
    Tags(super::annotations::TagRead),
    /// The local copy (first) of an opened server file (second) was saved with changes.
    RemoteEdited(crate::remote_files::RemoteCopy),
}

/// Where a folder opened from the list shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Destination {
    /// In this list.
    Here,
    /// In a new tab (several files were opened at once).
    NewTab,
}

impl Async {
    /// A failure for the status bar, worded there.
    pub(super) fn failed(failure: impl std::error::Error + Send + Sync + 'static) -> Async {
        Async::Browsing(super::browsing::BrowsingMsg::Notice(Notice::failure(failure)))
    }
}

impl FileList {
    /// Tells the window (through the list) about saved changes of opened server files.
    pub(crate) fn remote_edit_notify(&self) -> crate::remote_files::Notify {
        self.link.remote_edit_notify()
    }

    /// Sends a result to the list from a worker thread.
    pub(super) fn sender(&self) -> impl Fn(Async) + Send + 'static {
        self.link.sender()
    }

    /// Takes everything the list's workers delivered.
    pub(super) fn receive(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        let mut changed = false;
        while let Some(msg) = self.pump.next() {
            changed = true;
            self.receive_async(views, msg, cx);
        }
        changed |= self.receive_search();
        changed |= self.receive_listing(cx);
        if changed {
            cx.notify();
        }
    }

    fn receive_async(&mut self, views: &mut ViewStates, msg: Async, cx: &mut Context<Self>) {
        match msg {
            Async::Browsing(m) => self.browsing.receive(m, self.core.local_folder()),
            Async::Annotations(m) => {
                // A list sorted by what arrived sorts again (media facts, checksums).
                let arrived = self.annotations.receive(m, self.core.content());
                if self.sorted_by_needing(arrived) {
                    self.resort();
                }
            }
            Async::OpenFolder(folder, Destination::NewTab) => {
                let place = crate::archive::settle(Place::Folder(folder));
                cx.emit(ListEvent::View(ViewEvent::OpenInNewTab(place)));
            }
            Async::OpenFolder(folder, Destination::Here) => {
                self.navigate(views, crate::archive::settle(Place::Folder(folder)), cx);
            }
            Async::ShowItem(folder, name) => {
                self.navigate(views, crate::archive::settle(Place::Folder(folder)), cx);
                self.browsing.reselect(vec![name]);
            }
            Async::Renamed { folder, old, new } => {
                // The list may show another folder by now: reselect only in the folder of the rename.
                if self.rename_in_results(&folder, &old, &new) {
                    // The results name the item anew themselves.
                } else if folder == self.core.folder() {
                    self.refresh(cx);
                    self.browsing.reselect(vec![new.clone()]);
                } else {
                    // An item a view picked in another folder: the view reads that folder again.
                    self.files_changed(views, std::slice::from_ref(&folder), cx);
                }
                // On a server no undo step tells the tabs: this list follows its own renamed folder itself.
                let case = filemar_platform::current().path_case();
                let item = |name: &OsStr| Place::Remote(RemotePath::parse(&folder)?).entry(name)?.item_path();
                if let (Some(from), Some(to)) = (item(&old), item(&new))
                    && let Some(place) = self.core.place().and_then(|place| place.rebased(&from, &to, case))
                {
                    self.navigate(views, place, cx);
                }
                let renames = vec![Rename { old, new }];
                match crate::archive::local_path(&folder) {
                    Some(folder) => cx.emit(ListEvent::Undo(UndoEntry::Rename { folder, renames })),
                    // Nothing on a server can be undone (the undo steps work on this computer's files).
                    None => OfficeStore::follow_on_server(&folder, &renames, cx),
                }
            }
            Async::RemoteEdited(copy) => cx.emit(ListEvent::RemoteEdited(copy)),
            Async::Created(path) => {
                // The undo entry names the item that was made; select and rename it only while its folder is shown.
                if path.parent() == Some(self.core.folder()) {
                    self.refresh(cx);
                    let name = path.file_name().map(OsStr::to_os_string).unwrap_or_default();
                    self.browsing.reselect(vec![name]);
                    self.rename.begin_after_reselect();
                }
                if let Some(path) = crate::archive::local_path(&path) {
                    cx.emit(ListEvent::Undo(UndoEntry::Created { paths: vec![path] }));
                }
            }
            Async::Changes(folder, changes) if folder == self.core.folder() => {
                self.apply_changes(views, &changes, cx);
            }
            Async::Changes(..) => {}
            Async::ResultsGone(stamp, gone) => self.remove_results(stamp, &gone),
            Async::FolderSize(size) => self.set_folder_size(size),
            Async::DeepGone(gone) => self.set_deep_gone(&gone),
            Async::Tags(read) => self.receive_tags(read, cx),
        }
    }
}

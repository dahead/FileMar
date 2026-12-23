//! The tag index (core `tags::index`) on a thread of its own: it is read from the config folder there, learns what
//! the lists read and what filemar writes, answers which items carry a tag, and is written back a few seconds
//! after the last change and at exit. The UI thread only sends messages and never waits for the file. Other filemar
//! processes write the same file: before writing and before answering which items carry a tag, the thread joins in
//! what they wrote since it last read or wrote the file (core `TagIndex::join`).

use crate::app_state::notices::{StoreNotice, StoreNotices};
use filemar_core::store;
use filemar_core::store::{ConfigDir, StoredFile};
use filemar_core::tags::{ItemTags, TagIndex};
use filemar_fs::path::{FileName, ItemPath, LocalPath, PathCase};
use filemar_fs::stamp::FileStamp;
use filemar_fs::tags::TagId;
use filemar_fs::transfer::Move;
use futures::channel::oneshot;
use gpui::{App, BorrowAppContext as _, Global};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

/// Changes are written this long after the last one.
const SAVE_DELAY: Duration = Duration::from_secs(3);

/// What the index is told or asked. Tags are kept only for items on this computer.
pub(crate) enum Msg {
    /// All items of a folder were read: the tagged ones.
    SyncFolder(LocalPath, Vec<(FileName, ItemTags)>),
    /// An item's tags (empty: none any more).
    Set(LocalPath, ItemTags),
    /// Items or folders were moved or renamed, those of one folder at once.
    Moved(Vec<Move<ItemPath>>),
    /// An item or folder is gone.
    Remove(LocalPath),
    /// The items carrying the tag, sent back on the channel.
    With(TagId, Sender<Vec<LocalPath>>),
    /// The items below the folder with their tags, sent back on the channel.
    Under(LocalPath, Sender<Vec<(LocalPath, ItemTags)>>),
    /// Forget every item (the settings window's "Clear data"); the index learns them again from the folders read.
    Clear,
    /// Write what is pending and end (at exit; workers may still hold a sender).
    Stop,
}

/// A sender for workers ([`items_with`], [`forget`]); set when the service starts.
static WORKERS: OnceLock<Sender<Msg>> = OnceLock::new();

/// The items carrying `tag` as the index knows them. Blocking: worker threads only.
pub(crate) fn items_with(tag: &TagId) -> Vec<LocalPath> {
    let Some(tx) = WORKERS.get() else { return Vec::new() };
    let (reply, rx) = channel();
    if tx.send(Msg::With(tag.clone(), reply)).is_err() {
        return Vec::new();
    }
    rx.recv().unwrap_or_default()
}

/// The tagged items below `folder` as the index knows them. Blocking: worker threads only.
pub(crate) fn items_under(folder: LocalPath) -> Vec<(LocalPath, ItemTags)> {
    let Some(tx) = WORKERS.get() else { return Vec::new() };
    let (reply, rx) = channel();
    if tx.send(Msg::Under(folder, reply)).is_err() {
        return Vec::new();
    }
    rx.recv().unwrap_or_default()
}

/// Tells the index from a worker that `path` is gone.
pub(crate) fn forget(path: LocalPath) {
    send_from_worker(Msg::Remove(path));
}

/// Sends `msg` to the index from a worker thread.
pub(crate) fn send_from_worker(msg: Msg) {
    if let Some(tx) = WORKERS.get() {
        let _ = tx.send(msg);
    }
}

pub(crate) struct TagIndexService {
    tx: Option<Sender<Msg>>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// What reading the file left out, once the thread has read it (taken by [`Self::take_report`]).
    report: Option<oneshot::Receiver<store::Report>>,
}

impl Global for TagIndexService {}

impl TagIndexService {
    /// The process's tag index (set at the start).
    pub(crate) fn get(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    pub(crate) fn start(dir: ConfigDir, case: PathCase) -> Self {
        let (tx, rx) = channel::<Msg>();
        let (report_tx, report) = oneshot::channel();
        let _ = WORKERS.set(tx.clone());
        let spawned = filemar_ui_base::worker::service("tag-index", move || {
            let file = dir.file(StoredFile::TagIndex);
            let (mut index, report): (TagIndex, _) = store::load(&file);
            filemar_ui_base::trace::load_report(StoredFile::TagIndex, &report);
            let _ = report_tx.send(report);
            index.set_case(case);
            let stamp = FileStamp::read(&file).ok();
            let mut disk = OnDisk { file, case, index: index.clone(), stamp };
            let mut saved = index.version();
            loop {
                let msg = if index.version() == saved {
                    rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
                } else {
                    rx.recv_timeout(SAVE_DELAY)
                };
                match msg {
                    Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => {
                        if index.version() != saved {
                            disk.save(&mut index);
                        }
                        return;
                    }
                    Ok(msg) => {
                        // A question changes the index only by what other processes wrote: with nothing of this
                        // process unsaved, the file already holds all of it.
                        let unchanged = index.version() == saved && matches!(msg, Msg::With(..) | Msg::Under(..));
                        handle(&mut index, &mut disk, msg);
                        if unchanged {
                            saved = index.version();
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => saved = disk.save(&mut index),
                }
            }
        });
        match spawned {
            Ok(thread) => Self { tx: Some(tx), thread: Some(thread), report: Some(report) },
            Err(_) => Self { tx: None, thread: None, report: None },
        }
    }

    /// Resolves with what reading the index file left out, once it is read; `None` after the first call.
    pub(crate) fn take_report(&mut self) -> Option<oneshot::Receiver<store::Report>> {
        self.report.take()
    }

    pub(crate) fn send(&self, msg: Msg) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(msg);
        }
    }

    /// Writes pending changes and stops the thread (at exit).
    pub(crate) fn finish(&mut self) {
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(Msg::Stop);
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Shows a card when the tag index, read on its own thread, could not be read in full.
pub(crate) fn watch(cx: &mut App) {
    let Some(loaded) = cx.update_global::<TagIndexService, _>(|t, _| t.take_report()) else { return };
    cx.spawn(async move |cx| {
        let Ok(report) = loaded.await else { return };
        if let Some(notice) = StoreNotice::of(StoredFile::TagIndex, &report) {
            cx.update(|cx| StoreNotices::show(notice, cx));
        }
    })
    .detach();
}

fn handle(index: &mut TagIndex, disk: &mut OnDisk, msg: Msg) {
    match msg {
        Msg::SyncFolder(folder, tagged) => {
            index.sync_folder(&folder, tagged.iter().map(|(n, t)| (n, t)));
        }
        Msg::Set(path, tags) => {
            index.set(&path, &tags);
        }
        Msg::Moved(moves) => index.follow(&moves),
        Msg::Remove(path) => index.remove(&path),
        Msg::Clear => index.clear(),
        Msg::With(tag, reply) => {
            disk.take_in(index);
            let _ = reply.send(index.paths_with(&tag));
        }
        Msg::Under(folder, reply) => {
            disk.take_in(index);
            let _ = reply.send(index.under(&folder));
        }
        Msg::Stop => {}
    }
}

/// The index file as this process last read or wrote it, so what other processes wrote since can be told from what
/// this one changed.
struct OnDisk {
    file: PathBuf,
    case: PathCase,
    /// The file's items then.
    index: TagIndex,
    /// The file's stamp then (`None`: there was no file).
    stamp: Option<FileStamp>,
}

impl OnDisk {
    /// Joins into `index` what another process wrote to the file since this process last read or wrote it. A file
    /// that cannot be read in full is left out: it would look as if every item had been untagged.
    fn take_in(&mut self, index: &mut TagIndex) {
        let stamp = FileStamp::read(&self.file).ok();
        if stamp == self.stamp {
            return;
        }
        self.stamp = stamp;
        let (mut theirs, report): (TagIndex, _) = store::load(&self.file);
        if !report.is_clean() {
            return;
        }
        theirs.set_case(self.case);
        index.join(&self.index, &theirs);
        self.index = theirs;
    }

    /// Writes `index` with what other processes wrote joined in, and returns the version that is on disk now.
    fn save(&mut self, index: &mut TagIndex) -> u64 {
        self.take_in(index);
        match store::save(&self.file, index) {
            Ok(()) => {
                self.index = index.clone();
                self.stamp = FileStamp::read(&self.file).ok();
            }
            Err(e) => filemar_ui_base::notice::error(filemar_i18n::tf!("tags.index_cannot_saved", e)),
        }
        index.version()
    }
}

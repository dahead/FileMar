//! The tag index (core `tags::index`) on a thread of its own: it is read from the config folder there, learns what
//! the lists read and what filemar writes, answers which items carry a tag, and is written back a few seconds
//! after the last change and at exit. The UI thread only sends messages and never waits for the file.

use crate::app_state::notices::{StoreNotice, StoreNotices};
use filemar_core::store;
use filemar_core::store::{ConfigDir, StoredFile};
use filemar_core::tags::{ItemTags, TagIndex};
use filemar_fs::path::{FileName, LocalPath, PathCase};
use filemar_fs::tags::TagId;
use futures::channel::oneshot;
use gpui::{App, BorrowAppContext as _, Global};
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
    /// An item or folder was moved or renamed.
    Move(LocalPath, LocalPath),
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
                            save(&index, &file);
                        }
                        return;
                    }
                    Ok(msg) => handle(&mut index, msg),
                    Err(RecvTimeoutError::Timeout) => saved = save(&index, &file),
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

fn handle(index: &mut TagIndex, msg: Msg) {
    match msg {
        Msg::SyncFolder(folder, tagged) => {
            index.sync_folder(&folder, tagged.iter().map(|(n, t)| (n, t)));
        }
        Msg::Set(path, tags) => {
            index.set(&path, &tags);
        }
        Msg::Move(from, to) => index.move_path(&from, &to),
        Msg::Remove(path) => index.remove(&path),
        Msg::Clear => index.clear(),
        Msg::With(tag, reply) => {
            let _ = reply.send(index.paths_with(&tag));
        }
        Msg::Under(folder, reply) => {
            let _ = reply.send(index.under(&folder));
        }
        Msg::Stop => {}
    }
}

/// Writes the index (when allowed) and returns the version that is on disk now.
fn save(index: &TagIndex, file: &std::path::Path) -> u64 {
    if let Err(e) = store::save(file, index) {
        filemar_ui_base::notice::error(filemar_i18n::tf!("tags.index_cannot_saved", e));
    }
    index.version()
}

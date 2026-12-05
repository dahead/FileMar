//! The tag index (core `tags::index`) on a thread of its own: it is read from the config folder there, learns what
//! the lists read and what filemar writes, answers which items carry a tag, and is written back a few seconds
//! after the last change and at exit. The UI thread only sends messages and never waits for the file.

use crate::app_state::notices::{Store, StoreNotice, StoreNotices};
use filemar_core::store;
use filemar_core::tags::{INDEX_FILE, TagIndex};
use filemar_fs::path::{LocalPath, PathCase};
use futures::channel::oneshot;
use gpui::{App, BorrowAppContext as _, Global};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

/// Changes are written this long after the last one.
const SAVE_DELAY: Duration = Duration::from_secs(3);

pub(crate) enum Msg {
    /// All items of a folder were read: the tagged ones (name, stored value).
    SyncFolder(PathBuf, Vec<(String, String)>),
    /// An item's stored value (`None`: no tags any more).
    Set(PathBuf, Option<String>),
    /// An item or folder was moved or renamed.
    Move(PathBuf, PathBuf),
    /// An item or folder is gone.
    Remove(PathBuf),
    /// The items carrying the tag (path, stored value), sent back on the channel.
    With(String, Sender<Vec<(PathBuf, String)>>),
    /// The items below the folder (path, stored value), sent back on the channel.
    Under(PathBuf, Sender<Vec<(PathBuf, String)>>),
    /// Write what is pending and end (at exit; workers may still hold a sender).
    Stop,
}

/// A sender for workers ([`items_with`], [`forget`]); set when the service starts.
static WORKERS: OnceLock<Sender<Msg>> = OnceLock::new();

/// The items carrying `tag` as the index knows them (path, stored value). Blocking: worker threads only.
pub(crate) fn items_with(tag: &str) -> Vec<(PathBuf, String)> {
    let Some(tx) = WORKERS.get() else { return Vec::new() };
    let (reply, rx) = channel();
    if tx.send(Msg::With(tag.to_owned(), reply)).is_err() {
        return Vec::new();
    }
    rx.recv().unwrap_or_default()
}

/// The tagged items below `folder` as the index knows them (path, stored value). Blocking: worker threads only.
pub(crate) fn items_under(folder: PathBuf) -> Vec<(PathBuf, String)> {
    let Some(tx) = WORKERS.get() else { return Vec::new() };
    let (reply, rx) = channel();
    if tx.send(Msg::Under(folder, reply)).is_err() {
        return Vec::new();
    }
    rx.recv().unwrap_or_default()
}

/// Tells the index from a worker that `path` is gone.
pub(crate) fn forget(path: PathBuf) {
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

    pub(crate) fn start(dir: PathBuf, case: PathCase) -> Self {
        let (tx, rx) = channel::<Msg>();
        let (report_tx, report) = oneshot::channel();
        let _ = WORKERS.set(tx.clone());
        let spawned = filemar_ui_base::worker::service("tag-index", move || {
            let file = dir.join(INDEX_FILE);
            let (mut index, report): (TagIndex, _) = store::load(&file);
            filemar_ui_base::trace::load_report("tag index", &report);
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
        if let Some(notice) = StoreNotice::of(Store::TagIndex, &report) {
            cx.update(|cx| StoreNotices::show(notice, cx));
        }
    })
    .detach();
}

fn handle(index: &mut TagIndex, msg: Msg) {
    match msg {
        Msg::SyncFolder(folder, tagged) => {
            index.sync_folder(&folder, tagged.iter().map(|(n, v)| (n.as_str(), v.as_str())));
        }
        Msg::Set(path, value) => {
            index.set(&path, value.as_deref());
        }
        // Tags are kept only for items on this computer: a move reported here is one of them.
        Msg::Move(from, to) => index.move_path(&LocalPath::from_system(from), &LocalPath::from_system(to)),
        Msg::Remove(path) => index.remove(&path),
        Msg::With(tag, reply) => {
            let found = index.paths_with(&tag).into_iter().map(|p| {
                let value = index.get(&p).unwrap_or_default().to_owned();
                (p.into_path_buf(), value)
            });
            let _ = reply.send(found.collect());
        }
        Msg::Under(folder, reply) => {
            let _ = reply.send(index.under(&folder).into_iter().map(|(p, v)| (p.into_path_buf(), v)).collect());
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

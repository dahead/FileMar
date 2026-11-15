//! The tag index (core `tags::index`) on a thread of its own: it is read from the config folder there, learns what
//! the lists read and what filemar writes, answers which items carry a tag, and is written back a few seconds
//! after the last change and at exit. The UI thread only sends messages and never waits for the file.

use filemar_core::paths::PathCase;
use filemar_core::store;
use filemar_core::tags::index::{INDEX_FILE, TagIndex};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

/// Changes are written this long after the last one.
const SAVE_DELAY: Duration = Duration::from_secs(3);

pub enum Msg {
    /// All items of a folder were read: the tagged ones (name, stored value).
    SyncFolder(PathBuf, Vec<(String, String)>),
    /// An item's stored value (`None`: no tags any more).
    #[expect(dead_code, reason = "sent by tagging (phase 25 step c)")]
    Set(PathBuf, Option<String>),
    /// An item or folder was moved or renamed.
    Move(PathBuf, PathBuf),
    /// An item or folder is gone.
    #[expect(dead_code, reason = "sent by the tag view (phase 25 step d)")]
    Remove(PathBuf),
    /// The items carrying the tag (path, stored value), sent back on the channel.
    #[expect(dead_code, reason = "asked by the tag view (phase 25 step d)")]
    With(String, Sender<Vec<(PathBuf, String)>>),
}

pub struct TagIndexService {
    tx: Option<Sender<Msg>>,
    thread: Option<std::thread::JoinHandle<()>>,
    saving: Arc<AtomicBool>,
}

impl TagIndexService {
    pub fn start(dir: PathBuf, case: PathCase) -> Self {
        let (tx, rx) = channel::<Msg>();
        let saving = Arc::new(AtomicBool::new(true));
        let save_ok = saving.clone();
        let spawned = std::thread::Builder::new().name("tag-index".into()).spawn(move || {
            let file = dir.join(INDEX_FILE);
            let mut index: TagIndex = store::load(&file);
            index.set_case(case);
            let mut saved = index.version();
            loop {
                let msg = if index.version() == saved {
                    rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
                } else {
                    rx.recv_timeout(SAVE_DELAY)
                };
                match msg {
                    Ok(msg) => handle(&mut index, msg),
                    Err(RecvTimeoutError::Timeout) => saved = save(&index, &file, &save_ok),
                    Err(RecvTimeoutError::Disconnected) => {
                        if index.version() != saved {
                            save(&index, &file, &save_ok);
                        }
                        return;
                    }
                }
            }
        });
        match spawned {
            Ok(thread) => Self { tx: Some(tx), thread: Some(thread), saving },
            Err(_) => Self { tx: None, thread: None, saving },
        }
    }

    pub fn send(&self, msg: Msg) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(msg);
        }
    }

    /// Writes nothing any more (self-test: the user's files stay as they are).
    pub fn disable(&self) {
        self.saving.store(false, Ordering::Relaxed);
    }

    /// Writes pending changes and stops the thread (at exit).
    pub fn finish(&mut self) {
        self.tx = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn handle(index: &mut TagIndex, msg: Msg) {
    match msg {
        Msg::SyncFolder(folder, tagged) => {
            index.sync_folder(&folder, tagged.iter().map(|(n, v)| (n.as_str(), v.as_str())));
        }
        Msg::Set(path, value) => {
            index.set(&path, value.as_deref());
        }
        Msg::Move(from, to) => index.move_path(&from, &to),
        Msg::Remove(path) => index.remove(&path),
        Msg::With(tag, reply) => {
            let found = index.paths_with(&tag).into_iter().map(|p| {
                let value = index.get(&p).unwrap_or_default().to_owned();
                (p, value)
            });
            let _ = reply.send(found.collect());
        }
    }
}

/// Writes the index (when allowed) and returns the version that is on disk now.
fn save(index: &TagIndex, file: &std::path::Path, allowed: &AtomicBool) -> u64 {
    if allowed.load(Ordering::Relaxed)
        && let Err(e) = store::save(file, index)
    {
        crate::notice::error(filemar_core::tf!("tags.index_cannot_saved", e));
    }
    index.version()
}

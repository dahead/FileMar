//! Watches the folders of the opened nodes' local copies (`notify`, one watcher and one thread for all, made when
//! the first copy that can be written back is opened). A program saves in several steps (a temporary file renamed
//! over the copy, a lock file next to it): a folder is looked at once its events were quiet for [`SETTLE`]; what
//! counts is whether the copy's size or time of last change differs from the last state written back.

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// Quiet time after a folder's last event before its copy is looked at.
const SETTLE: Duration = Duration::from_millis(400);

static WATCHER: Mutex<Option<RecommendedWatcher>> = Mutex::new(None);

fn with(f: impl FnOnce(&mut RecommendedWatcher)) {
    let mut watcher = WATCHER.lock().unwrap_or_else(PoisonError::into_inner);
    if watcher.is_none() {
        let (tx, rx) = channel();
        let made = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            if let Ok(event) = event
                && !matches!(event.kind, EventKind::Access(_))
            {
                let _ = tx.send(event.paths);
            }
        });
        let Ok(made) = made else { return };
        if std::thread::Builder::new().name("opened copies".into()).spawn(move || run(rx)).is_err() {
            return;
        }
        *watcher = Some(made);
    }
    if let Some(watcher) = watcher.as_mut() {
        f(watcher);
    }
}

/// Watches the folder `dir` of a copy.
pub(super) fn add(dir: &Path) {
    with(|w| {
        let _ = w.watch(dir, RecursiveMode::NonRecursive);
    });
}

/// Stops watching the folder `dir`.
pub(super) fn remove(dir: &Path) {
    with(|w| {
        let _ = w.unwatch(dir);
    });
}

/// The folder an event's path names: the path itself where it is one of the copies' folders, else its parent.
fn folder_of(path: &Path) -> Option<PathBuf> {
    let parent = path.parent()?;
    let is_copy_folder = |p: &Path| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("open-"));
    if is_copy_folder(path) { Some(path.to_path_buf()) } else { Some(parent.to_path_buf()) }
}

fn run(rx: Receiver<Vec<PathBuf>>) {
    let mut dirty: HashSet<PathBuf> = HashSet::new();
    loop {
        let wait = if dirty.is_empty() { Duration::from_secs(3600) } else { SETTLE };
        match rx.recv_timeout(wait) {
            Ok(paths) => dirty.extend(paths.iter().filter_map(|p| folder_of(p))),
            Err(RecvTimeoutError::Timeout) => {
                for dir in dirty.drain() {
                    super::changed(&dir);
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

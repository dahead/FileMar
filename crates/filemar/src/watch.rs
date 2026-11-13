//! Folder watcher (`notify`, non-recursive), one per process as a GPUI global: every file list registers the folder
//! it shows ([`FolderWatch::show`]), every window the folders expanded in its navigation pane
//! ([`FolderWatch::watch_for_window`]). This is the one path on which "a folder changed" travels: the lists showing
//! the folder merge the change, and every window hears of it (`Root::folder_contents_changed`) for what it keeps
//! of folders besides the lists. The changed entries of a folder are reported once its events have been quiet
//! for [`DEBOUNCE`], so a burst of changes (copying 1,000 files) is applied in one go. Only the named entries are
//! read again ([`Changed::Entries`]); a full reload ([`Changed::All`]) happens only when the folder itself changed,
//! the watcher lost events, or too much changed. Access events (opening and reading files – including filemar's own
//! thumbnails) are ignored.

use crate::app::Root;
use crate::list::FileList;
use futures::StreamExt as _;
use gpui::{App, BorrowAppContext as _, Global, WeakEntity};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

const DEBOUNCE: Duration = Duration::from_millis(30);
/// A folder that changes continuously is still updated at least this often.
const MAX_DELAY: Duration = Duration::from_millis(500);
/// More distinct changed entries than this in one batch: reading the folder again is cheaper.
const MAX_ENTRIES: usize = 20_000;

#[derive(Clone)]
pub enum Changed {
    /// These entries of the folder changed, appeared or disappeared.
    Entries(Vec<OsString>),
    /// Read the whole folder again.
    All,
}

enum Event {
    Path(PathBuf),
    /// The watcher lost events: every watched folder may have changed.
    Rescan,
}

struct Dirty {
    folder: PathBuf,
    /// The changed names, each once: a file written continuously sends an event per write, and repeats must
    /// neither allocate nor count towards [`MAX_ENTRIES`].
    entries: HashSet<OsString>,
    all: bool,
    first: Instant,
    last: Instant,
}

pub struct FolderWatch {
    watcher: Option<RecommendedWatcher>,
    rx: Receiver<Event>,
    /// The lists and the folder each shows (empty: nothing to watch).
    lists: Vec<(WeakEntity<FileList>, PathBuf)>,
    /// The windows and the folders expanded in the navigation pane of each.
    windows: Vec<(WeakEntity<Root>, Vec<PathBuf>)>,
    /// Folders watched by the OS watcher.
    watched: Vec<PathBuf>,
    /// A folder a list shows could not be watched, and the user was told (once: the reason is one for all).
    failure_told: bool,
    dirty: Vec<Dirty>,
}

/// A settled change: the folder, the lists showing it and what changed.
type Settled = (PathBuf, Vec<WeakEntity<FileList>>, Changed);

impl Global for FolderWatch {}

impl FolderWatch {
    /// The process's watcher, started on first use with the task that delivers the changes.
    fn ensure(cx: &mut App) {
        if cx.has_global::<FolderWatch>() {
            return;
        }
        let (wake_tx, mut wake_rx) = futures::channel::mpsc::unbounded::<()>();
        let (tx, rx) = channel();
        let watcher = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
            let Ok(event) = result else {
                let _ = tx.send(Event::Rescan);
                let _ = wake_tx.unbounded_send(());
                return;
            };
            if matches!(event.kind, EventKind::Access(_)) {
                return;
            }
            if event.need_rescan() {
                let _ = tx.send(Event::Rescan);
            }
            for path in event.paths {
                let _ = tx.send(Event::Path(path));
            }
            let _ = wake_tx.unbounded_send(());
        });
        let watcher = watcher
            .map_err(|e| {
                crate::notice::error(filemar_core::tf!(
                    "Changes in folders do not show by themselves: the system's watcher is not available ({})",
                    e
                ))
            })
            .ok();
        cx.set_global(FolderWatch {
            watcher,
            rx,
            lists: Vec::new(),
            windows: Vec::new(),
            watched: Vec::new(),
            failure_told: false,
            dirty: Vec::new(),
        });
        cx.spawn(async move |cx| {
            while wake_rx.next().await.is_some() {
                // Deliver once the folder has been quiet; events arriving meanwhile only move the time.
                loop {
                    while wake_rx.try_recv().is_ok() {}
                    let (changed, wait) = cx.update_global::<FolderWatch, _>(|w, _| w.changed());
                    cx.update(|cx| deliver(changed, cx));
                    let Some(wait) = wait else { break };
                    cx.background_executor().timer(wait).await;
                }
            }
        })
        .detach();
    }

    /// `list` now shows `folder` (`None`: nothing, or a folder that cannot be watched: ZIP, virtual).
    pub fn show(list: WeakEntity<FileList>, folder: Option<&Path>, cx: &mut App) {
        FolderWatch::ensure(cx);
        cx.update_global::<FolderWatch, _>(|w, _| {
            w.lists.retain(|(l, _)| l.entity_id() != list.entity_id() && l.upgrade().is_some());
            if let Some(folder) = folder {
                w.lists.push((list, folder.to_path_buf()));
            }
            w.sync();
        });
    }

    /// `window` now has `folders` expanded in its navigation pane (all of them, replacing the ones before).
    pub fn watch_for_window(window: WeakEntity<Root>, folders: Vec<PathBuf>, cx: &mut App) {
        FolderWatch::ensure(cx);
        cx.update_global::<FolderWatch, _>(|w, _| {
            w.windows.retain(|(other, _)| other.entity_id() != window.entity_id() && other.upgrade().is_some());
            if !folders.is_empty() {
                w.windows.push((window, folders));
            }
            w.sync();
        });
    }

    /// The list `id` went away (its tab closed).
    pub fn forget(id: gpui::EntityId, cx: &mut App) {
        if cx.has_global::<FolderWatch>() {
            cx.update_global::<FolderWatch, _>(|w, _| {
                w.lists.retain(|(l, _)| l.entity_id() != id);
                w.sync();
            });
        }
    }

    /// Watches exactly the folders of the registered lists and windows. A folder that could not be watched is not
    /// counted as watched: the next change of the registrations tries it again (the limit of watches may have
    /// room by then).
    fn sync(&mut self) {
        let Some(watcher) = &mut self.watcher else { return };
        let mut wanted: Vec<PathBuf> = Vec::with_capacity(self.lists.len());
        let of_lists = self.lists.iter().map(|(_, folder)| folder);
        for folder in of_lists.chain(self.windows.iter().flat_map(|(_, folders)| folders)) {
            if !wanted.contains(folder) {
                wanted.push(folder.clone());
            }
        }
        for old in &self.watched {
            if !wanted.contains(old) {
                let _ = watcher.unwatch(old);
            }
        }
        let mut watched = Vec::with_capacity(wanted.len());
        for new in wanted {
            if self.watched.contains(&new) {
                watched.push(new);
                continue;
            }
            match watcher.watch(&new, RecursiveMode::NonRecursive) {
                Ok(()) => watched.push(new),
                // A folder of the navigation pane may be gone; a list shows its own error for that.
                Err(e) if self.lists.iter().any(|(_, folder)| *folder == new) && new.is_dir() => {
                    if !std::mem::replace(&mut self.failure_told, true) {
                        crate::notice::error(filemar_core::tf!(
                            "Changes in {} do not show by themselves ({}). Refresh the folder to see them.",
                            new.display(),
                            e
                        ));
                    }
                }
                Err(_) => {}
            }
        }
        self.watched = watched;
    }

    fn mark(&mut self, folder: &Path, entry: Option<&OsStr>, now: Instant) {
        let i = match self.dirty.iter().position(|d| d.folder == folder) {
            Some(i) => i,
            None => {
                let entries = HashSet::new();
                let d = Dirty { folder: folder.to_path_buf(), entries, all: false, first: now, last: now };
                self.dirty.push(d);
                self.dirty.len() - 1
            }
        };
        let d = &mut self.dirty[i];
        d.last = now;
        match entry {
            _ if d.all => {}
            Some(name) if d.entries.contains(name) => {}
            Some(name) if d.entries.len() < MAX_ENTRIES => {
                d.entries.insert(name.to_owned());
            }
            _ => {
                d.all = true;
                d.entries = HashSet::new();
            }
        }
    }

    /// The lists of folders whose changes have settled, with what changed, and how long until the next folder
    /// settles.
    fn changed(&mut self) -> (Vec<Settled>, Option<Duration>) {
        let now = Instant::now();
        while let Ok(event) = self.rx.try_recv() {
            match event {
                Event::Rescan => {
                    for folder in self.watched.clone() {
                        self.mark(&folder, None, now);
                    }
                }
                Event::Path(path) => {
                    if self.watched.contains(&path) {
                        // The folder itself changed (deleted, renamed, attributes).
                        self.mark(&path, None, now);
                    } else if let (Some(parent), Some(name)) = (path.parent(), path.file_name())
                        && self.watched.iter().any(|w| w == parent)
                    {
                        self.mark(parent, Some(name), now);
                    }
                }
            }
        }
        let mut out = Vec::new();
        let mut wait = None::<Duration>;
        let mut i = 0;
        while i < self.dirty.len() {
            let d = &self.dirty[i];
            let due = (d.last + DEBOUNCE).min(d.first + MAX_DELAY);
            if due > now {
                let left = due - now;
                wait = Some(wait.map_or(left, |w| w.min(left)));
                i += 1;
                continue;
            }
            let d = self.dirty.swap_remove(i);
            let changed = if d.all {
                Changed::All
            } else {
                let mut entries: Vec<OsString> = d.entries.into_iter().collect();
                entries.sort_unstable();
                Changed::Entries(entries)
            };
            let lists = self.lists.iter().filter(|(_, f)| *f == d.folder).map(|(l, _)| l.clone()).collect();
            out.push((d.folder, lists, changed));
        }
        (out, wait)
    }
}

/// Hands the changes to the lists showing the folders – each list merges the entries itself (a list in a
/// background tab re-reads when it is shown again, see `FileList::folder_changed`) – and to every window.
fn deliver(changed: Vec<Settled>, cx: &mut App) {
    if changed.is_empty() {
        return;
    }
    let windows: Vec<_> = crate::windows::Windows::get(cx).list.iter().map(|w| w.handle).collect();
    for (folder, lists, what) in changed {
        for list in lists {
            let _ = list.update(cx, |l, cx| l.folder_changed(what.clone(), cx));
        }
        let entries = match &what {
            Changed::Entries(names) => Some(names.as_slice()),
            Changed::All => None,
        };
        for window in &windows {
            let _ = window.update(cx, |root, _, cx| root.folder_contents_changed(&folder, entries, cx));
        }
    }
}

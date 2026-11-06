//! Folder watcher of one window (`notify`, non-recursive): watches the folders shown by its tabs and reports the
//! changed entries of a folder once its events have been quiet for [`DEBOUNCE`], so a burst of changes (copying
//! 1,000 files) is applied in one go. Only the named entries are read again ([`Changed::Entries`]); a full reload
//! ([`Changed::All`]) happens only when the folder itself changed, the watcher lost events, or too much changed.
//! Access events (opening and reading files – including filemar's own thumbnails) are ignored.

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

const DEBOUNCE: Duration = Duration::from_millis(30);
/// A folder that changes continuously is still updated at least this often.
const MAX_DELAY: Duration = Duration::from_millis(500);
/// More changed entries than this in one batch: reading the folder again is cheaper.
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
    entries: Vec<OsString>,
    all: bool,
    first: Instant,
    last: Instant,
}

pub struct FolderWatch {
    watcher: Option<RecommendedWatcher>,
    rx: Receiver<Event>,
    /// Watched folders, in the order of the tabs (compared each frame without allocating).
    watched: Vec<PathBuf>,
    dirty: Vec<Dirty>,
}

impl FolderWatch {
    pub fn new(ctx: egui::Context) -> Self {
        let (tx, rx) = channel();
        let watcher = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
            let Ok(event) = result else {
                let _ = tx.send(Event::Rescan);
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
            ctx.request_repaint_after(DEBOUNCE);
        });
        let watcher = watcher.map_err(|e| eprintln!("folder watcher unavailable: {e}")).ok();
        Self { watcher, rx, watched: Vec::new(), dirty: Vec::new() }
    }

    /// Watches exactly `folders` (cheap when nothing changed).
    pub fn sync<'a>(&mut self, folders: impl Iterator<Item = &'a Path> + Clone) {
        let same = folders.clone().eq(self.watched.iter().map(PathBuf::as_path));
        if same {
            return;
        }
        let Some(watcher) = &mut self.watcher else { return };
        let wanted: Vec<PathBuf> = folders.map(Path::to_path_buf).collect();
        for old in &self.watched {
            if !wanted.contains(old) {
                let _ = watcher.unwatch(old);
            }
        }
        for new in &wanted {
            if !self.watched.contains(new)
                && let Err(e) = watcher.watch(new, RecursiveMode::NonRecursive)
            {
                eprintln!("cannot watch {}: {e}", new.display());
            }
        }
        self.watched = wanted;
    }

    fn mark(&mut self, folder: &Path, entry: Option<OsString>, now: Instant) {
        let i = match self.dirty.iter().position(|d| d.folder == folder) {
            Some(i) => i,
            None => {
                let d = Dirty { folder: folder.to_path_buf(), entries: Vec::new(), all: false, first: now, last: now };
                self.dirty.push(d);
                self.dirty.len() - 1
            }
        };
        let d = &mut self.dirty[i];
        d.last = now;
        match entry {
            Some(name) if !d.all && d.entries.len() < MAX_ENTRIES => d.entries.push(name),
            _ => {
                d.all = true;
                d.entries = Vec::new();
            }
        }
    }

    /// Folders whose changes have settled, with what changed; schedules a repaint for those still settling.
    pub fn changed(&mut self, ctx: &egui::Context, out: &mut Vec<(PathBuf, Changed)>) {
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
                        let parent = parent.to_path_buf();
                        self.mark(&parent, Some(name.to_owned()), now);
                    }
                }
            }
        }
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
            let mut d = self.dirty.swap_remove(i);
            let changed = if d.all {
                Changed::All
            } else {
                d.entries.sort_unstable();
                d.entries.dedup();
                Changed::Entries(d.entries)
            };
            out.push((d.folder, changed));
        }
        if let Some(wait) = wait {
            ctx.request_repaint_after(wait);
        }
    }
}

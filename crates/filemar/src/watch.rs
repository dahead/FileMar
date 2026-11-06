//! Folder watcher of one window (`notify`, non-recursive): watches the folders shown by its tabs and reports a
//! folder as changed once its events have been quiet for [`DEBOUNCE`], so a burst of changes (copying 1,000 files)
//! reloads the folder once instead of 1,000 times. Access events (opening and reading files – including filemar's
//! own thumbnails) are ignored.

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

const DEBOUNCE: Duration = Duration::from_millis(30);
/// A folder that changes continuously is still reloaded at least this often.
const MAX_DELAY: Duration = Duration::from_millis(500);

struct Dirty {
    folder: PathBuf,
    first: Instant,
    last: Instant,
}

pub struct FolderWatch {
    watcher: Option<RecommendedWatcher>,
    rx: Receiver<PathBuf>,
    /// Watched folders, in the order of the tabs (compared each frame without allocating).
    watched: Vec<PathBuf>,
    dirty: Vec<Dirty>,
}

impl FolderWatch {
    pub fn new(ctx: egui::Context) -> Self {
        let (tx, rx) = channel();
        let watcher = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
            let Ok(event) = result else { return };
            if matches!(event.kind, EventKind::Access(_)) {
                return;
            }
            for path in event.paths {
                // The event names the changed entry; its folder is the watched one (or the folder itself changed).
                if let Some(parent) = path.parent() {
                    let _ = tx.send(parent.to_path_buf());
                }
                let _ = tx.send(path);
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

    /// Folders whose changes have settled; schedules a repaint for those still settling.
    pub fn changed(&mut self, ctx: &egui::Context, out: &mut Vec<PathBuf>) {
        let now = Instant::now();
        while let Ok(path) = self.rx.try_recv() {
            if !self.watched.contains(&path) {
                continue;
            }
            match self.dirty.iter_mut().find(|d| d.folder == path) {
                Some(d) => d.last = now,
                None => self.dirty.push(Dirty { folder: path, first: now, last: now }),
            }
        }
        let mut wait = None::<Duration>;
        self.dirty.retain(|d| {
            let due = (d.last + DEBOUNCE).min(d.first + MAX_DELAY);
            if due <= now {
                out.push(d.folder.clone());
                return false;
            }
            let left = due - now;
            wait = Some(wait.map_or(left, |w| w.min(left)));
            true
        });
        if let Some(wait) = wait {
            ctx.request_repaint_after(wait);
        }
    }
}

//! What the plugin keeps and decides: per window the folder its list shows and the canvas's size; the trees scanned
//! last (a folder inside one of them is shown from it, without reading the disk); at most one scan at a time, on a
//! thread of its own with a cancellable job in the status bar. A window whose folder no tree holds starts a scan of
//! it, or waits for the running one when that covers the folder or another window still needs it.

use crate::map;
use crate::scan::{self, Progress};
use crate::text::Texts;
use crate::tree::{Tree, strip_prefix};
use filemar_plugin_api::canvas::DisplayList;
use filemar_plugin_api::{Host, JobShow};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;

/// The canvas view's id.
pub const SURFACE: &str = "map";
/// Scanned trees kept (the least recently shown goes first).
const TREES_KEPT: usize = 3;

#[derive(Default)]
struct Window {
    folder: PathBuf,
    size: (f32, f32),
    /// The user cancelled the scan this window waited for: it says so until the folder changes or "Rescan".
    stopped: bool,
    /// The folder the next scan for this window starts at, instead of its folder ("Rescan" of a tree's root).
    scan_from: Option<PathBuf>,
}

struct Running {
    root: PathBuf,
    cancel: Arc<AtomicBool>,
    progress: Arc<Progress>,
    /// Its job in the status bar; 0: none yet.
    job: u64,
}

#[derive(Default)]
struct Inner {
    windows: HashMap<String, Window>,
    /// The most recently shown last.
    trees: Vec<Arc<Tree>>,
    scan: Option<Running>,
}

pub struct Shared {
    pub host: Host,
    inner: Mutex<Inner>,
    /// The plugin unloads: no scan starts, nothing is drawn.
    stopping: AtomicBool,
    threads: Mutex<Vec<JoinHandle<()>>>,
}

fn under(path: &Path, root: &Path) -> bool {
    strip_prefix(path, root).is_some()
}

impl Shared {
    pub fn new(host: Host) -> Arc<Shared> {
        Arc::new(Shared { host, inner: Mutex::default(), stopping: AtomicBool::new(false), threads: Mutex::default() })
    }

    /// The plugin unloads: the running scan stops and its thread ends.
    pub fn stop(&self) {
        self.stopping.store(true, Ordering::Relaxed);
        self.hidden();
        let threads = std::mem::take(&mut *self.threads.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
        for thread in threads {
            let _ = thread.join();
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// `window` shows the view next to a list that shows `folder`.
    pub fn shown(self: &Arc<Self>, window: &str, folder: &str) {
        let mut inner = self.lock();
        let w = inner.windows.entry(window.to_owned()).or_default();
        if w.folder != Path::new(folder) {
            *w = Window { folder: PathBuf::from(folder), size: w.size, ..Window::default() };
        }
        drop(inner);
        self.update(window);
    }

    /// The canvas in `window` has a new size.
    pub fn sized(self: &Arc<Self>, window: &str, width: f32, height: f32) {
        self.lock().windows.entry(window.to_owned()).or_default().size = (width, height);
        self.update(window);
    }

    /// No window shows the view any more: a running scan stops.
    pub fn hidden(&self) {
        let mut inner = self.lock();
        inner.windows.clear();
        if let Some(scan) = &inner.scan {
            scan.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// "Rescan" in `window`: the tree that holds its folder is scanned again from its root, else the folder.
    pub fn rescan(self: &Arc<Self>, window: &str) {
        let mut inner = self.lock();
        let Some(folder) = inner.windows.get(window).map(|w| w.folder.clone()) else { return };
        let root = inner.trees.iter().find(|t| t.find(&folder).is_some()).map(|t| t.root.clone());
        inner.trees.retain(|t| t.find(&folder).is_none());
        if let Some(w) = inner.windows.get_mut(window) {
            (w.stopped, w.scan_from) = (false, root);
        }
        drop(inner);
        self.update(window);
    }

    /// The user refreshed a list showing `folder`: the trees holding it are scanned again where they show.
    pub fn refreshed(self: &Arc<Self>, folder: &Path) {
        let mut inner = self.lock();
        let old: Vec<PathBuf> =
            inner.trees.iter().filter(|t| t.find(folder).is_some()).map(|t| t.root.clone()).collect();
        if old.is_empty() {
            return;
        }
        inner.trees.retain(|t| t.find(folder).is_none());
        let windows: Vec<String> = inner
            .windows
            .iter_mut()
            .filter_map(|(id, w)| {
                let root = old.iter().find(|r| under(&w.folder, r))?;
                (w.stopped, w.scan_from) = (false, Some(root.clone()));
                Some(id.clone())
            })
            .collect();
        drop(inner);
        for window in windows {
            self.update(&window);
        }
    }

    /// The user cancelled the scan (the header's "Cancel", or the job's in the status bar when `job` is it).
    pub fn cancel_scan(&self, job: Option<u64>) {
        let mut inner = self.lock();
        let Inner { windows, scan, .. } = &mut *inner;
        let Some(scan) = scan.as_ref().filter(|s| job.is_none_or(|j| j == s.job)) else { return };
        scan.cancel.store(true, Ordering::Relaxed);
        for w in windows.values_mut().filter(|w| under(&w.folder, &scan.root)) {
            w.stopped = true;
        }
    }

    /// Draws every window again (after a scan, or in another language).
    pub fn update_all(self: &Arc<Self>) {
        let windows: Vec<String> = self.lock().windows.keys().cloned().collect();
        for window in windows {
            self.update(&window);
        }
    }

    /// Draws what `window` shows now (starting a scan if it needs one).
    fn update(self: &Arc<Self>, window: &str) {
        if self.stopping.load(Ordering::Relaxed) {
            return;
        }
        let list = self.decide(&mut self.lock(), window);
        if let Some(list) = list {
            let _ = self.host.canvas_present(SURFACE, Some(window), &list);
        }
    }

    fn decide(self: &Arc<Self>, inner: &mut Inner, window: &str) -> Option<DisplayList> {
        let w = inner.windows.get(window)?;
        let (size, folder, stopped) = (w.size, w.folder.clone(), w.stopped);
        let from = w.scan_from.clone().unwrap_or_else(|| folder.clone());
        if size.0 <= 0.0 || size.1 <= 0.0 || folder.as_os_str().is_empty() {
            return None;
        }
        let t = Texts::new(self.host);
        let shown = folder.to_string_lossy();
        if !folder.is_absolute() {
            return Some(map::message(&shown, &t.text("Disk usage shows the folders of drives", &[]), None, size));
        }
        let found = inner.trees.iter().enumerate().rev().find_map(|(k, tree)| Some((k, tree.find(&folder)?)));
        if let Some((k, node)) = found {
            let tree = inner.trees.remove(k);
            inner.trees.push(tree.clone());
            return Some(map::map(&tree, node, size, &t));
        }
        if stopped {
            let link = (map::RESCAN, t.text("Rescan", &[]), t.text("Scan the folder again", &[]));
            return Some(map::message(&shown, &t.text("The scan was cancelled", &[]), Some(link), size));
        }
        match &inner.scan {
            Some(s) if under(&folder, &s.root) && !s.cancel.load(Ordering::Relaxed) => {
                let p = &s.progress;
                let done = (p.bytes.load(Ordering::Relaxed), p.files.load(Ordering::Relaxed));
                Some(map::progress(&shown, done, size, &t))
            }
            Some(s) => {
                let needed =
                    inner.windows.iter().any(|(id, w)| id != window && !w.stopped && under(&w.folder, &s.root));
                if needed {
                    let root = s.root.to_string_lossy();
                    return Some(map::message(&shown, &t.text("Waiting for the scan of {}", &[&root]), None, size));
                }
                // Nobody needs it any more: it stops, and this window's scan starts when it has.
                s.cancel.store(true, Ordering::Relaxed);
                Some(map::progress(&shown, (0, 0), size, &t))
            }
            None => {
                if let Some(w) = inner.windows.get_mut(window) {
                    w.scan_from = None;
                }
                self.start(inner, from);
                Some(map::progress(&shown, (0, 0), size, &t))
            }
        }
    }

    /// Starts scanning `root` on a thread of its own.
    fn start(self: &Arc<Self>, inner: &mut Inner, root: PathBuf) {
        let (cancel, progress) = (Arc::new(AtomicBool::new(false)), Arc::new(Progress::default()));
        inner.scan = Some(Running { root: root.clone(), cancel: cancel.clone(), progress: progress.clone(), job: 0 });
        let me = self.clone();
        let spawned = std::thread::Builder::new().name("disk-usage".into()).spawn(move || {
            me.run(root, &cancel, &progress);
        });
        match spawned {
            Ok(thread) => {
                let mut threads = self.threads.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                threads.retain(|t| !t.is_finished());
                threads.push(thread);
            }
            Err(e) => {
                inner.scan = None;
                self.host.error(&format!("cannot start the scan: {e}"));
            }
        }
    }

    fn run(self: &Arc<Self>, root: PathBuf, cancel: &Arc<AtomicBool>, progress: &Progress) {
        let t = Texts::new(self.host);
        let title = t.text("Disk usage of {}", &[&root.to_string_lossy()]);
        let job = self.host.job_start(&title, JobShow { cancellable: true, status_bar: true }).unwrap_or(0);
        let mine = |s: &Option<Running>| s.as_ref().is_some_and(|s| Arc::ptr_eq(&s.cancel, cancel));
        if let Some(scan) = self.lock().scan.as_mut().filter(|s| Arc::ptr_eq(&s.cancel, cancel)) {
            scan.job = job;
        }
        let tree = scan::scan(&root, cancel, progress, &mut || {
            let (bytes, files) = (progress.bytes.load(Ordering::Relaxed), progress.files.load(Ordering::Relaxed));
            if job != 0 {
                let _ = self.host.job_progress(job, None, 0, 0, &t.size_in_files(bytes, files));
            }
            let waiting: Vec<String> =
                self.lock().windows.iter().filter(|(_, w)| under(&w.folder, &root)).map(|(id, _)| id.clone()).collect();
            for window in waiting {
                self.update(&window);
            }
        });
        if job != 0 {
            let _ = self.host.job_end(job);
        }
        let mut inner = self.lock();
        if mine(&inner.scan) {
            inner.scan = None;
        }
        if let Some(tree) = tree {
            inner.trees.retain(|t| !under(&t.root, &root));
            inner.trees.push(Arc::new(tree));
            if inner.trees.len() > TREES_KEPT {
                inner.trees.remove(0);
            }
        }
        drop(inner);
        self.update_all();
    }
}

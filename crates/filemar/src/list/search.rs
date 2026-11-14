//! Search results in the list: searching the shown folder's subfolders by name (Ctrl+Shift+F) or by content
//! (Ctrl+Shift+I) replaces the items with the hits, streamed from a worker. Every hit keeps its folder (the
//! "Folder" column) and, for the full-text search, its first matching line (the "Match" column). Leaving the
//! search shows the folder again (from the list's cache, at once).

use super::FileList;
use filemar_core::control::Control;
use filemar_core::listing::Listing;
use filemar_core::listing::filter::TextFilter;
use filemar_core::search::{self, SearchOptions};
use gpui::Context;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Hits are sent to the UI in batches of this many, or at least this often.
const BATCH_HITS: usize = 256;
const BATCH_TIME: Duration = Duration::from_millis(60);

/// What the search box does with its text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Scope {
    /// Filter the shown folder (live, per keystroke).
    #[default]
    Folder,
    /// Find items by name in all subfolders.
    Subfolders,
    /// Find files containing the text in all subfolders.
    Contents,
}

impl Scope {
    pub fn label(self) -> &'static str {
        match self {
            Scope::Folder => filemar_core::i18n::t("This folder"),
            Scope::Subfolders => filemar_core::i18n::t("Subfolders"),
            Scope::Contents => filemar_core::i18n::t("File contents"),
        }
    }
}

/// Hits found since the last batch.
#[derive(Default)]
struct Batch {
    listing: Listing,
    /// Folders first seen in this batch (relative to the searched folder), in id order.
    new_dirs: Vec<String>,
    item_dir: Vec<u32>,
    matches: Vec<String>,
}

enum Msg {
    Hits(Box<Batch>),
    Done,
}

/// The search results shown by a list.
pub(super) struct Results {
    pub scope: Scope,
    pub query: String,
    /// Folders of the hits, relative to the searched folder ("" = the folder itself).
    pub dirs: Vec<String>,
    /// Folder id per item.
    pub item_dir: Vec<u32>,
    /// First matching line per item ("12: text"); empty for a search by name.
    pub matches: Vec<String>,
    rx: Option<Receiver<Msg>>,
    control: Control,
    pub started: Instant,
    pub elapsed: Option<Duration>,
}

impl Drop for Results {
    fn drop(&mut self) {
        self.control.cancel();
    }
}

impl Results {
    pub fn is_running(&self) -> bool {
        self.rx.is_some()
    }
}

impl FileList {
    pub fn search_scope(&self) -> Option<Scope> {
        self.search.as_ref().map(|r| r.scope)
    }

    /// How long the finished search took.
    pub fn search_elapsed(&self) -> Option<Duration> {
        self.search.as_ref().and_then(|r| r.elapsed)
    }

    pub fn is_search_running(&self) -> bool {
        self.search.as_ref().is_some_and(Results::is_running) || (self.is_container_searched() && self.loader.is_some())
    }

    /// Starts (or restarts) a search below the shown folder; an empty query leaves the search.
    pub fn start_search(&mut self, scope: Scope, query: &str, cx: &mut Context<Self>) {
        // A plugin's folder has no folders on the disk to search: the plugin of a container that can be searched
        // is asked for the matches; anywhere else the box filters the loaded items.
        if filemar_core::virtual_folder::plugin_folder(&self.folder).is_some() {
            let query = if scope == Scope::Folder { "" } else { query };
            if !self.search_container(query, cx) {
                self.leave_search(cx);
            }
            return;
        }
        if scope == Scope::Folder || query.trim().is_empty() {
            self.leave_search(cx);
            return;
        }
        self.run_search(scope, query);
        self.watch_folder(cx);
        cx.notify();
    }

    /// Starts a search for a non-empty query (hidden items as shown in the list).
    pub(super) fn run_search(&mut self, scope: Scope, query: &str) {
        if self.search.is_none() {
            // Keep the folder's items in the cache, so leaving the search shows them at once.
            let folder = self.folder.clone();
            self.stash();
            self.folder = folder;
        }
        self.loader = None;
        self.listing = Listing::default();
        self.reset_names();
        self.order.clear();
        self.view.clear();
        self.sel.reset(0);
        self.error = None;
        self.message = None;
        self.rename = None;
        self.load_generation += 1;
        self.scroll.reset_to = Some(super::geom::V2::ZERO);
        let control = Control::new();
        let (tx, rx) = channel();
        let options = SearchOptions { include_hidden: self.show_hidden, ..Default::default() };
        spawn(self, scope, query.to_owned(), options, control.clone(), tx);
        self.search = Some(Results {
            scope,
            query: query.to_owned(),
            dirs: Vec::new(),
            item_dir: Vec::new(),
            matches: Vec::new(),
            rx: Some(rx),
            control,
            started: Instant::now(),
            elapsed: None,
        });
    }

    /// Shows the folder again instead of the search results (from the cache, at once); the search box keeps its text.
    pub fn leave_search(&mut self, cx: &mut Context<Self>) {
        // A container whose plugin searched it shows its children again.
        self.search_container("", cx);
        if self.search.is_none() {
            return;
        }
        let find = std::mem::take(&mut self.find);
        let folder = self.folder.clone();
        self.show_folder(folder, cx);
        self.find = find;
        self.rebuild_view();
    }

    /// Stops a running search, keeping the hits found so far.
    pub fn stop_search(&mut self) {
        if let Some(r) = &mut self.search {
            r.control.cancel();
        }
    }

    /// Takes the hits found since the last call; returns whether anything changed.
    pub(super) fn receive_search(&mut self) -> bool {
        let Some(r) = &mut self.search else { return false };
        let Some(rx) = &r.rx else { return false };
        let mut changed = false;
        let first_new = self.listing.len() as u32;
        loop {
            match rx.try_recv() {
                Ok(Msg::Hits(batch)) => {
                    let batch = *batch;
                    self.listing.append(batch.listing);
                    r.dirs.extend(batch.new_dirs);
                    r.item_dir.extend(batch.item_dir);
                    r.matches.extend(batch.matches);
                    self.sel.resize(self.listing.len());
                    changed = true;
                }
                Ok(Msg::Done) | Err(TryRecvError::Disconnected) => {
                    r.rx = None;
                    r.elapsed = Some(r.started.elapsed());
                    changed = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        let added = first_new..self.listing.len() as u32;
        if !added.is_empty() {
            // The new hits are sorted on their own and merged in: sorting all hits again for every batch made a
            // long search quadratic on the UI thread.
            if self.plugins.order.sort.is_some() {
                // Sorted by a plugin column: its texts are looked up for every item anyway.
                self.order.extend(added);
                self.sort_by_plugin();
            } else {
                let mut new: Vec<u32> = added.collect();
                filemar_core::listing::sort::sort_indices(&self.listing, &mut new, self.sort);
                filemar_core::listing::sort::merge_sorted(&self.listing, &mut self.order, &new, self.sort);
            }
            self.rebuild_view();
        }
        changed
    }

    /// Full path of item `i`: search hits lie in subfolders.
    pub(super) fn item_path(&self, i: usize) -> PathBuf {
        if let Some(entry) = self.trash_entry(i) {
            return entry.real.clone();
        }
        if let Some(real) = self.real_path(i) {
            return real.to_path_buf();
        }
        if let Some(path) = self.entry_path(i) {
            return path;
        }
        match &self.search {
            Some(r) => {
                // One allocation: folder, relative folder and name pushed into a path of the right size.
                let dir = &r.dirs[r.item_dir[i] as usize];
                let name = self.listing.os_name(i);
                let size = self.folder.as_os_str().len() + dir.len() + name.len() + 2;
                let mut path = PathBuf::with_capacity(size);
                path.push(&self.folder);
                if !dir.is_empty() {
                    path.push(dir);
                }
                path.push(name);
                path
            }
            None => self.listing.path(&self.folder, i),
        }
    }

    /// Folder of item `i`.
    pub(super) fn item_folder(&self, i: usize) -> PathBuf {
        if let Some(parent) = self.trash_entry(i).and_then(|e| e.real.parent()) {
            return parent.to_path_buf();
        }
        if let Some(parent) = self.real_path(i).and_then(std::path::Path::parent) {
            return parent.to_path_buf();
        }
        match &self.search {
            Some(r) => self.folder.join(&r.dirs[r.item_dir[i] as usize]),
            None => self.folder.clone(),
        }
    }

    /// Text of the "Folder" column: the searched folder's name plus the relative folder.
    pub(super) fn result_folder(&self, i: usize, out: &mut String) {
        out.clear();
        // An entry of a virtual file system that lies deeper than the level: its chain.
        if self.in_vfs_level() {
            let separator = crate::plugins::virtual_folders::info(&self.folder).map(|i| i.separator);
            if self.entry_folder(i, separator.as_deref().unwrap_or("/"), out) {
                return;
            }
        }
        if let Some(parent) = self.trash_entry(i).and_then(|e| e.original.parent()) {
            out.push_str(&parent.to_string_lossy());
            return;
        }
        if let Some(parent) = self.real_path(i).and_then(std::path::Path::parent) {
            out.push_str(&parent.to_string_lossy());
            return;
        }
        let Some(r) = &self.search else { return };
        out.push_str(&self.folder.file_name().map_or_else(|| self.folder.to_string_lossy(), |n| n.to_string_lossy()));
        let dir = &r.dirs[r.item_dir[i] as usize];
        if !dir.is_empty() {
            out.push(std::path::MAIN_SEPARATOR);
            out.push_str(dir);
        }
    }

    pub(super) fn result_match(&self, i: usize) -> &str {
        self.search.as_ref().and_then(|r| r.matches.get(i)).map_or("", String::as_str)
    }
}

/// Collects hits into batches and interns their folders; shared by the content search's worker threads.
struct Collector {
    root: PathBuf,
    dirs: HashMap<PathBuf, u32>,
    batch: Batch,
    last_send: Instant,
    tx: Sender<Msg>,
    wake: super::loader::Wake,
}

impl Collector {
    /// Adds the hit `name` in folder `parent`.
    fn add(&mut self, parent: &Path, name: &OsStr, meta: filemar_core::listing::ItemMeta, matched: Option<String>) {
        // Looked up by reference: most hits share a folder seen before, which costs no allocation.
        let dir = match self.dirs.get(parent) {
            Some(&dir) => dir,
            None => {
                let next = self.dirs.len() as u32;
                let rel = parent.strip_prefix(&self.root).unwrap_or(parent);
                self.batch.new_dirs.push(rel.to_string_lossy().into_owned());
                self.dirs.insert(parent.to_path_buf(), next);
                next
            }
        };
        self.batch.listing.push_os(name, meta);
        self.batch.item_dir.push(dir);
        if let Some(m) = matched {
            self.batch.matches.push(m);
        }
        if self.batch.listing.len() >= BATCH_HITS || self.last_send.elapsed() >= BATCH_TIME {
            self.flush();
        }
    }

    fn flush(&mut self) {
        if self.batch.listing.is_empty() && self.batch.new_dirs.is_empty() {
            return;
        }
        let batch = std::mem::take(&mut self.batch);
        if self.tx.send(Msg::Hits(Box::new(batch))).is_ok() {
            (self.wake)();
        }
        self.last_send = Instant::now();
    }
}

fn spawn(list: &FileList, scope: Scope, query: String, options: SearchOptions, control: Control, tx: Sender<Msg>) {
    let reader = list.platform.dir_reader();
    let root = list.folder.clone();
    let wake = list.wake.clone();
    let _ = std::thread::Builder::new().name("search".into()).spawn(move || {
        let collector = Arc::new(Mutex::new(Collector {
            root: root.clone(),
            dirs: HashMap::new(),
            batch: Batch::default(),
            last_send: Instant::now(),
            tx: tx.clone(),
            wake: wake.clone(),
        }));
        let lock = || collector.lock().unwrap_or_else(|e| e.into_inner());
        match scope {
            Scope::Subfolders => {
                if let Some(filter) = TextFilter::new(&query) {
                    search::name_search(&root, &filter, reader.as_ref(), &options, &control, &mut |hit| {
                        lock().add(hit.dir, hit.name, hit.meta, None);
                    });
                }
            }
            Scope::Contents => {
                search::content_search(&root, &query, reader.as_ref(), &options, &control, &|hit| {
                    let (Some(parent), Some(name)) = (hit.path.parent(), hit.path.file_name()) else { return };
                    lock().add(parent, name, hit.meta, Some(format!("{}: {}", hit.line, hit.snippet)));
                });
            }
            Scope::Folder => {}
        }
        lock().flush();
        let _ = tx.send(Msg::Done);
        wake();
    });
}

//! The search threads: they walk below the searched folder, collect the hits in batches with their folders
//! interned, and report the folder they are in, so the window shows that the search is still running and where.

use super::results::{HitDir, HitFolder};
use crate::list::FileList;
use filemar_fs::control::Control;
use filemar_fs::listing::TextFilter;
use filemar_fs::listing::{ItemVec, Listing};
use filemar_fs::path::{LocalPath, Place};
use filemar_fs::search::{self, LineMatch, SavedSearch, SearchOptions, Unreadable};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Hits are sent to the UI in batches of this many, or at least this often.
const BATCH_HITS: usize = 256;
const BATCH_TIME: Duration = Duration::from_millis(60);
/// The folder being searched is reported at most this often.
const FOLDER_TIME: Duration = Duration::from_millis(120);

/// Hits found since the last batch.
#[derive(Default)]
pub(super) struct Batch {
    pub(crate) listing: Listing,
    /// Folders first seen in this batch, in id order.
    pub(crate) new_dirs: Vec<HitFolder>,
    pub(crate) item_dir: ItemVec<HitDir>,
    pub(crate) matches: ItemVec<LineMatch>,
}

pub(super) enum Msg {
    Hits(Box<Batch>),
    /// The folder the walk entered.
    Folder(PathBuf),
    /// The search ended (finished or stopped), with the folders it could not read.
    Done(Unreadable),
}

/// What a search looks for.
pub(super) enum Job {
    /// Names containing (or matching the wildcard pattern of) the text.
    Names(String),
    /// Files containing the text.
    Contents(String),
    /// A saved search's criteria.
    Saved(Box<SavedSearch>),
}

/// Collects hits into batches and interns their folders; shared by the content search's worker threads.
struct Collector {
    root: PathBuf,
    dirs: HashMap<PathBuf, HitDir>,
    batch: Batch,
    last_send: Instant,
    last_folder: Option<Instant>,
    tx: Sender<Msg>,
    wake: crate::list::loader::Wake,
}

impl Collector {
    /// Adds the hit `name` in folder `parent`.
    fn add(&mut self, parent: &Path, name: &OsStr, meta: filemar_fs::listing::ItemMeta, matched: Option<LineMatch>) {
        // Looked up by reference: most hits share a folder seen before, which costs no allocation.
        let dir = match self.dirs.get(parent) {
            Some(&dir) => dir,
            None => {
                let next = HitDir::nth(self.dirs.len());
                let rel = parent.strip_prefix(&self.root).unwrap_or(parent);
                self.batch.new_dirs.push(HitFolder::new(rel));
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

    /// The walk entered `dir`: reported unless a folder was reported just before.
    fn entered(&mut self, dir: &Path) {
        if self.last_folder.is_some_and(|t| t.elapsed() < FOLDER_TIME) {
            return;
        }
        self.last_folder = Some(Instant::now());
        if self.tx.send(Msg::Folder(dir.to_path_buf())).is_ok() {
            (self.wake)();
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

/// Calls `f` with each folder the walk enters: the walk hands every entry of a folder the same path, so a new
/// address or length means a new folder.
fn on_new_folder(mut f: impl FnMut(&Path)) -> impl FnMut(&Path) {
    let mut last = (0usize, 0usize);
    move |dir: &Path| {
        let key = (dir.as_os_str().as_encoded_bytes().as_ptr() as usize, dir.as_os_str().len());
        if key != last {
            last = key;
            f(dir);
        }
    }
}

/// Starts the search thread for `job` below `root`.
pub(super) fn spawn(
    list: &FileList,
    root: &Place,
    job: Job,
    options: SearchOptions,
    control: Control,
    tx: Sender<Msg>,
) {
    let reader = filemar_platform::current().dir_reader();
    // Names and contents are searched in a folder on this computer only (not inside an archive).
    let (local, root) = (root.local_folder().cloned(), root.to_path());
    let wake = list.link.wake();
    let (failed, wake_failed) = (tx.clone(), wake.clone());
    let started = filemar_ui_base::worker::spawn("search", move || {
        let collector = Arc::new(Mutex::new(Collector {
            root: root.clone(),
            dirs: HashMap::new(),
            batch: Batch::default(),
            last_send: Instant::now(),
            last_folder: None,
            tx: tx.clone(),
            wake: wake.clone(),
        }));
        let lock = || collector.lock().unwrap_or_else(|e| e.into_inner());
        let mut entered = on_new_folder(|dir| lock().entered(dir));
        let unreadable = match job {
            Job::Names(query) => match (TextFilter::new(&query), &local) {
                (Some(filter), Some(local)) => {
                    let (mut hits, mut lower) = (0, String::new());
                    search::walk(local, reader.as_ref(), &options, &control, &mut |dir, name, meta| {
                        entered(dir);
                        lower.clear();
                        lower.extend(name.to_string_lossy().chars().flat_map(char::to_lowercase));
                        if filter.matches(&lower) {
                            hits += 1;
                            lock().add(dir, name, *meta, None);
                        }
                        hits < options.max_results
                    })
                }
                _ => Unreadable::default(),
            },
            Job::Contents(query) => match &local {
                Some(local) => {
                    let mut accept = |dir: &LocalPath, _: &OsStr, _: &filemar_fs::listing::ItemMeta| {
                        entered(dir);
                        true
                    };
                    let add_hit = |hit: filemar_fs::search::ContentHit| {
                        let (Some(parent), Some(name)) = (hit.path.parent(), hit.path.file_name()) else { return };
                        lock().add(parent, name, hit.meta, Some(hit.found.clone()));
                    };
                    let reader = reader.as_ref();
                    search::content_search_where(local, &query, reader, &options, &control, &mut accept, &add_hit)
                        .unreadable
                }
                None => Unreadable::default(),
            },
            Job::Saved(saved) => match &local {
                Some(local) => {
                    let mut progress = |dir: &LocalPath| lock().entered(dir);
                    let add_hit = |hit: filemar_fs::search::SavedHit<'_>| {
                        lock().add(hit.dir, hit.name, hit.meta, hit.found.cloned());
                    };
                    let max = options.max_results;
                    search::run_saved_search(&saved, local, reader.as_ref(), max, &control, &mut progress, &add_hit)
                        .unreadable
                }
                None => Unreadable::default(),
            },
        };
        lock().flush();
        let _ = tx.send(Msg::Done(unreadable));
        wake();
    });
    // Without its thread the search ends at once instead of running for ever.
    if !started && failed.send(Msg::Done(Unreadable::default())).is_ok() {
        wake_failed();
    }
}

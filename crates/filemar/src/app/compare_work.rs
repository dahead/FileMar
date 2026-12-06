//! The worker of "Compare the two lists": compares the listings; in content mode the bytes of every pair of files of
//! equal size, with "Compare subfolders" everything below every pair of folders. Results are kept per name (below a
//! folder: per path below the lists' folders) with what they were read at, so comparing again after a change reads
//! only what changed. Folder results also need both lists unchanged since they were read (a new read, F5, or the
//! window's own file operations below the folders drop them: changes deep inside leave a folder's own times as
//! they were).

use filemar_fs::compare::{self, CompareOptions, Comparison};
use filemar_fs::compare::{BytePair, ByteVerdict, FileStamp, TreeCompare};
use filemar_fs::control::Control;
use filemar_fs::listing::DirReader;
use filemar_fs::listing::Listing;
use filemar_fs::path::{LocalPath, PathCase};
use filemar_fs::time::Timestamp;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Pairs compared by their contents so far, of how many (both 0 outside content mode and "Compare subfolders").
#[derive(Default)]
pub(super) struct Progress {
    pub(crate) done: AtomicUsize,
    pub(crate) total: AtomicUsize,
}

impl Progress {
    /// `(done, total)` while contents are being compared.
    pub(super) fn get(&self) -> Option<(usize, usize)> {
        let total = self.total.load(Ordering::Relaxed);
        (total > 0).then(|| (self.done.load(Ordering::Relaxed), total))
    }
}

/// What a folder result was read at: the modification and change times of both folders.
type FolderStamp = [Option<Timestamp>; 4];

/// Results of one pair of folders (the two lists').
#[derive(Default)]
pub(super) struct ContentCache {
    folders: (LocalPath, LocalPath),
    /// Byte comparisons: key → (what they were read at, same).
    files: HashMap<String, (FileStamp, bool)>,
    /// Subfolder comparisons: name key → (what they were read at, same); valid for `trees_for` only.
    trees: HashMap<String, (FolderStamp, bool)>,
    /// The lists' reads and the options the folder results belong to.
    trees_for: Option<((u64, u64), CompareOptions)>,
    /// Counts up whenever the folder results are dropped: a worker started before stores none of its own.
    generation: u64,
}

impl ContentCache {
    /// Drops the folder results (files below the folders changed).
    pub(super) fn forget_trees(&mut self) {
        self.trees.clear();
        self.generation += 1;
    }
}

/// What a comparison works on: both listings, and their folders when their files can be read (content mode,
/// "Compare subfolders").
pub(super) struct Job {
    pub(crate) a: Arc<Listing>,
    pub(crate) b: Arc<Listing>,
    pub(crate) folders: Option<(LocalPath, LocalPath)>,
    /// The lists' reads (the `load` of `ListingStamp::index`): folder results are kept while they stay.
    pub(crate) loads: (u64, u64),
    pub(crate) reader: Arc<dyn DirReader>,
    pub(crate) case: PathCase,
    pub(crate) options: CompareOptions,
}

fn lock(cache: &Mutex<ContentCache>) -> std::sync::MutexGuard<'_, ContentCache> {
    cache.lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs on a worker thread.
pub(super) fn run(job: Job, control: &Control, progress: &Progress, cache: &Mutex<ContentCache>) -> Comparison {
    let mut result = compare::compare(&job.a, &job.b, job.case, job.options);
    let compare::Pending { files: pending, folders } = result.take_pending();
    let Some((dir_a, dir_b)) = job.folders.as_ref() else { return result };
    if pending.is_empty() && folders.is_empty() {
        return result;
    }
    progress.total.store(pending.len() + folders.len(), Ordering::Relaxed);
    let generation = {
        let mut cache = lock(cache);
        if cache.folders != (dir_a.clone(), dir_b.clone()) {
            *cache = ContentCache { folders: (dir_a.clone(), dir_b.clone()), ..Default::default() };
        }
        let trees_for = Some((job.loads, job.options));
        if cache.trees_for != trees_for {
            cache.forget_trees();
            cache.trees_for = trees_for;
        }
        cache.generation
    };
    let mut done = 0;
    for &(i, j) in &pending {
        // Stopped (the × of the progress chip, or no longer wanted): the times decide for the pairs left.
        if control.is_cancelled() {
            return result;
        }
        let (ia, ib) = (job.a.item(i), job.b.item(j));
        let key = job.case.key(job.a.name(i));
        let times = [ia.modified, job.a.changed(i), ib.modified, job.b.changed(j)];
        let (path_a, path_b) = (dir_a.join(job.a.os_name(i)), dir_b.join(job.b.os_name(j)));
        let pair = BytePair { a: &path_a, b: &path_b, key: &key, stamp: (ia.size, times) };
        match same_bytes(&pair, control, cache) {
            Some(same) => result.settle((i, j), same),
            None if control.is_cancelled() => return result,
            // Unreadable (locked, no access): the times decide, as in fast mode.
            None => {}
        }
        done += 1;
        progress.done.store(done, Ordering::Relaxed);
    }
    let walk = TreeCompare::new(job.reader.as_ref(), (dir_a, dir_b), job.case, job.options);
    for &(i, j) in &folders {
        if control.is_cancelled() {
            break;
        }
        let (ia, ib) = (job.a.item(i), job.b.item(j));
        let (path_a, path_b) = (dir_a.join(job.a.os_name(i)), dir_b.join(job.b.os_name(j)));
        if walk.enters(&path_a, &path_b, (ia.attrs(), ib.attrs())) {
            let key = job.case.key(job.a.name(i)).into_owned();
            let stamp = [ia.modified, job.a.changed(i), ib.modified, job.b.changed(j)];
            let known = lock(cache).trees.get(&key).copied();
            let same = match known {
                Some((read_at, same)) if read_at == stamp => same,
                _ => {
                    let mut bytes = |pair: &BytePair| same_bytes(pair, control, cache);
                    let Ok(verdict) = walk.same(&path_a, &path_b, &key, control, &mut bytes) else { break };
                    let mut cache = lock(cache);
                    // A verdict that rests on what could not be read (a file whose times stood in for its bytes, a
                    // folder left out, a stopped compare) is not kept: comparing again reads it again.
                    if cache.generation == generation && !verdict.unread && !control.is_cancelled() {
                        cache.trees.insert(key, (stamp, verdict.same));
                    }
                    verdict.same
                }
            };
            result.settle((i, j), same);
        }
        done += 1;
        progress.done.store(done, Ordering::Relaxed);
    }
    result
}

/// Whether two files of equal size hold the same bytes, from the cache while they did not change since they were
/// read. `None`: unreadable, or stopped.
fn same_bytes(pair: &BytePair, control: &Control, cache: &Mutex<ContentCache>) -> Option<bool> {
    if let Some(&(read_at, same)) = lock(cache).files.get(pair.key)
        && read_at == pair.stamp
    {
        return Some(same);
    }
    let same = match compare::compare_bytes(pair.a, pair.b, control) {
        ByteVerdict::Same => true,
        ByteVerdict::Differs => false,
        ByteVerdict::Unreadable(_) | ByteVerdict::Stopped => return None,
    };
    lock(cache).files.insert(pair.key.to_owned(), (pair.stamp, same));
    Some(same)
}

/// Whether `changed` (a folder a file operation changed) lies in one of the compared folders or below.
pub(super) fn inside(changed: &Path, folders: (&Path, &Path)) -> bool {
    changed.starts_with(folders.0) || changed.starts_with(folders.1)
}

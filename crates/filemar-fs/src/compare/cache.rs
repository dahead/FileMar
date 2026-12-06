//! Comparing the two lists with everything that needs files read ([`compare_lists`]): the listings, in content mode
//! the bytes of every pair of files of equal size, with "Compare subfolders" everything below every pair of folders.
//! Results are kept in a [`PairCache`] per name (below a folder: per path below the lists' folders) with what they
//! were read at, so comparing again after a change reads only what changed. Folder results also need both lists
//! unchanged since they were read (a new read, or [`PairCache::forget_trees`] after files below the folders changed:
//! changes deep inside leave a folder's own times as they were). How far the reading is shows a [`ProgressCount`].

use super::bytes::{ByteVerdict, compare_bytes};
use super::listings::{self, CompareOptions, Comparison, Verdict};
use super::sides::Sides;
use super::tree::{BytePair, FolderVerdict, PairStamp, RelPath, Times, TreeCompare};
use crate::control::Control;
use crate::listing::{DirReader, ItemIx, Listing};
use crate::path::{LocalPath, PathCase};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// How far counted work is: `done` of `total`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
}

/// The pairs compared by their contents so far, of how many, counted by the worker and read by whoever shows it.
#[derive(Default)]
pub struct ProgressCount {
    done: AtomicUsize,
    total: AtomicUsize,
}

impl ProgressCount {
    /// How far it is (`None` while nothing is compared by its contents).
    pub fn get(&self) -> Option<Progress> {
        let total = self.total.load(Ordering::Relaxed);
        (total > 0).then(|| Progress { done: self.done.load(Ordering::Relaxed), total })
    }

    fn start(&self, total: usize) {
        self.total.store(total, Ordering::Relaxed);
    }

    fn set_done(&self, done: usize) {
        self.done.store(done, Ordering::Relaxed);
    }
}

/// Which read of its folder a listing came from: every new read has another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ReadId(u64);

impl ReadId {
    pub const fn new(read: u64) -> Self {
        ReadId(read)
    }
}

/// A kept verdict with what it was read at.
#[derive(Clone, Copy)]
struct Kept<S> {
    read_at: S,
    verdict: Verdict,
}

/// What the kept folder results belong to: the lists' reads and the options.
#[derive(Clone, Copy, PartialEq, Eq)]
struct TreesFor {
    reads: Sides<ReadId>,
    options: CompareOptions,
}

#[derive(Default)]
struct Results {
    /// The pair of folders the results are of.
    folders: Sides<LocalPath>,
    /// Byte comparisons of files, with the stamp of the pair.
    files: HashMap<RelPath, Kept<PairStamp>>,
    /// Subfolder comparisons, with the times of both folders; valid for `trees_for` only.
    trees: HashMap<RelPath, Kept<Sides<Times>>>,
    trees_for: Option<TreesFor>,
    /// Counts up whenever the folder results are dropped: a worker started before stores none of its own.
    generation: u64,
}

impl Results {
    fn forget_trees(&mut self) {
        self.trees.clear();
        self.generation += 1;
    }
}

/// The results kept between comparisons of one pair of folders (another pair starts it anew). Shared with the
/// worker that compares.
#[derive(Default)]
pub struct PairCache(Mutex<Results>);

impl PairCache {
    /// Drops the folder results (files below the folders changed).
    pub fn forget_trees(&self) {
        self.lock().forget_trees();
    }

    fn lock(&self) -> MutexGuard<'_, Results> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Makes the cache one of `job`'s folders, reads and options; the generation its folder results belong to.
    fn begin(&self, job: &ListsJob, folders: &Sides<LocalPath>) -> u64 {
        let mut results = self.lock();
        if results.folders != *folders {
            *results = Results { folders: folders.clone(), ..Default::default() };
        }
        let trees_for = Some(TreesFor { reads: job.reads, options: job.options });
        if results.trees_for != trees_for {
            results.forget_trees();
            results.trees_for = trees_for;
        }
        results.generation
    }

    /// Whether two files of equal size hold the same bytes, from the kept results while they did not change since
    /// they were read.
    fn same_bytes(&self, pair: &BytePair, control: &Control) -> ByteVerdict {
        if let Some(kept) = self.lock().files.get(&pair.key)
            && kept.read_at == pair.stamp
        {
            return kept.verdict.into();
        }
        let found = compare_bytes(&pair.paths.a, &pair.paths.b, control);
        if let Some(verdict) = found.verdict() {
            self.lock().files.insert(pair.key.clone(), Kept { read_at: pair.stamp, verdict });
        }
        found
    }
}

/// What a comparison of the two lists works on.
pub struct ListsJob {
    pub listings: Sides<Arc<Listing>>,
    /// The lists' folders when their files can be read (`None`: the listings alone decide).
    pub folders: Option<Sides<LocalPath>>,
    /// The reads the listings came from: folder results are kept while they stay.
    pub reads: Sides<ReadId>,
    pub reader: Arc<dyn DirReader>,
    pub case: PathCase,
    pub options: CompareOptions,
}

/// Compares the two lists of `job` (on a worker thread: it reads files). Stopped through `control`, the times
/// decide for the pairs not read yet.
pub fn compare_lists(job: &ListsJob, control: &Control, progress: &ProgressCount, cache: &PairCache) -> Comparison {
    let listed = job.listings.as_ref().map(|l| l.as_ref());
    let mut result = listings::compare(listed.a, listed.b, job.case, job.options);
    let pending = result.take_pending();
    let Some(folders) = job.folders.as_ref() else { return result };
    if pending.is_empty() {
        return result;
    }
    progress.start(pending.len());
    let generation = cache.begin(job, folders);
    let dirs = folders.as_ref();
    let paths = |pair: Sides<ItemIx>| dirs.zip(listed.zip(pair)).map(|(dir, (l, i))| dir.join(l.os_name(i)));
    let key = |pair: Sides<ItemIx>| RelPath::top(job.case.key(listed.a.name(pair.a)));
    let mut done = 0;
    for &pair in &pending.files {
        // Stopped (or no longer wanted): the times decide for the pairs left.
        if control.is_cancelled() {
            return result;
        }
        let bytes = BytePair { paths: paths(pair), key: key(pair), stamp: PairStamp::of(listed, pair) };
        match cache.same_bytes(&bytes, control) {
            ByteVerdict::Stopped => return result,
            ByteVerdict::Same => result.settle(pair, Verdict::Same),
            ByteVerdict::Differs => result.settle(pair, Verdict::Differs),
            // Locked, no access: the times decide, as in fast mode.
            ByteVerdict::Unreadable(_) => {}
        }
        done += 1;
        progress.set_done(done);
    }
    let walk = TreeCompare::new(job.reader.as_ref(), dirs, job.case, job.options);
    for &pair in &pending.folders {
        if control.is_cancelled() {
            break;
        }
        let inner = paths(pair);
        let attrs = listed.zip(pair).map(|(l, i)| l.item(i).attrs());
        if walk.enters(inner.as_ref(), attrs) {
            let key = key(pair);
            let stamp = listed.zip(pair).map(|(l, i)| Times::of(l, i));
            let known = cache.lock().trees.get(&key).copied().filter(|kept| kept.read_at == stamp);
            let verdict = match known {
                Some(kept) => kept.verdict,
                None => {
                    let mut bytes = |pair: &BytePair| cache.same_bytes(pair, control);
                    let Ok(found) = walk.same(inner, key.clone(), control, &mut bytes) else { break };
                    let mut results = cache.lock();
                    // A verdict that rests on what could not be read (a file whose times stood in for its bytes, a
                    // folder left out, a stopped compare) is not kept: comparing again reads it again.
                    if let FolderVerdict::Read(verdict) = found
                        && results.generation == generation
                        && !control.is_cancelled()
                    {
                        results.trees.insert(key, Kept { read_at: stamp, verdict });
                    }
                    found.verdict()
                }
            };
            result.settle(pair, verdict);
        }
        done += 1;
        progress.set_done(done);
    }
    result
}

/// Whether `changed` (a folder a file operation changed) lies in one of the compared `folders` or below.
pub fn inside(changed: &Path, folders: Sides<&Path>) -> bool {
    changed.starts_with(folders.a) || changed.starts_with(folders.b)
}

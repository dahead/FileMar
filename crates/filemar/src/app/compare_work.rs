//! The worker of "Compare the two lists": compares the listings and, in content mode, the bytes of every pair of
//! files of equal size. Byte results are kept per name with the sizes and times they were read at, so comparing
//! again after a change reads only what changed.

use filemar_core::compare::{self, CompareOptions, Comparison};
use filemar_core::control::Control;
use filemar_core::listing::Listing;
use filemar_core::paths::PathCase;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Pairs compared byte by byte so far, of how many (both 0 outside content mode).
#[derive(Default)]
pub(super) struct Progress {
    pub done: AtomicUsize,
    pub total: AtomicUsize,
}

impl Progress {
    /// `(done, total)` while bytes are being compared.
    pub fn get(&self) -> Option<(usize, usize)> {
        let total = self.total.load(Ordering::Relaxed);
        (total > 0).then(|| (self.done.load(Ordering::Relaxed), total))
    }
}

/// What a byte comparison result was read at: the size, and the modification and change times of both files (the
/// change time also moves when a tool writes a file and puts its old modification time back).
type FileStamp = (u64, [i64; 4]);

/// Byte comparison results of one pair of folders: name key → (what they were read at, same).
#[derive(Default)]
pub(super) struct ContentCache {
    folders: (PathBuf, PathBuf),
    results: HashMap<String, (FileStamp, bool)>,
}

/// What a comparison works on: both listings, and their folders when their files can be read (content mode).
pub(super) struct Job {
    pub a: Arc<Listing>,
    pub b: Arc<Listing>,
    pub folders: Option<(PathBuf, PathBuf)>,
    pub case: PathCase,
    pub options: CompareOptions,
}

/// Runs on a worker thread.
pub(super) fn run(job: Job, control: &Control, progress: &Progress, cache: &Mutex<ContentCache>) -> Comparison {
    let mut result = compare::compare(&job.a, &job.b, job.case, job.options);
    let Some((dir_a, dir_b)) = job.folders else { return result };
    if result.pending.is_empty() {
        return result;
    }
    let pending = std::mem::take(&mut result.pending);
    progress.total.store(pending.len(), Ordering::Relaxed);
    {
        let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
        if cache.folders != (dir_a.clone(), dir_b.clone()) {
            *cache = ContentCache { folders: (dir_a.clone(), dir_b.clone()), results: HashMap::new() };
        }
    }
    for (n, &(i, j)) in pending.iter().enumerate() {
        // Stopped (the × of the progress chip, or no longer wanted): the times decide for the pairs left.
        if control.is_cancelled() {
            break;
        }
        let (ia, ib) = (job.a.item(i as usize), job.b.item(j as usize));
        let key = job.case.key(job.a.name(i as usize)).into_owned();
        let times = [ia.modified, job.a.changed(i as usize), ib.modified, job.b.changed(j as usize)];
        let stamp: FileStamp = (ia.size, times);
        let known = cache.lock().unwrap_or_else(|e| e.into_inner()).results.get(&key).copied();
        let same = match known {
            Some((read_at, same)) if read_at == stamp => Some(same),
            _ => {
                let path_a = dir_a.join(job.a.os_name(i as usize));
                let path_b = dir_b.join(job.b.os_name(j as usize));
                match filemar_core::file_ops::same_content(&path_a, &path_b, control) {
                    Ok(same) => {
                        let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
                        cache.results.insert(key, (stamp, same));
                        Some(same)
                    }
                    Err(_) if control.is_cancelled() => break,
                    // Unreadable (locked, no access): the times decide, as in fast mode.
                    Err(_) => None,
                }
            }
        };
        if let Some(same) = same {
            result.settle((i, j), same);
        }
        progress.done.store(n + 1, Ordering::Relaxed);
    }
    result
}

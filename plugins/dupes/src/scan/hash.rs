//! The checksum stage: XXH3-128 of a file's first bytes, which sorts out most files of the same size before they
//! are compared whole. Several threads read at once (fast on SSDs, few enough for disks); the caller polls the
//! bytes read for its progress.

use super::Cancelled;
use super::os::{self, FileId};
use super::walk::Files;
use std::fs::File;
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;
use twox_hash::XxHash3_128;

/// Bytes the first checksum covers.
pub(super) const HEAD: u64 = 64 * 1024;
/// Read buffer per thread.
const BUFFER: usize = 1 << 20;
/// Threads reading at once.
const MAX_THREADS: usize = 4;
/// How often the progress is polled.
const POLL: Duration = Duration::from_millis(50);

/// A file's checksum, and its identity when asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Hashed {
    pub hash: u128,
    pub id: Option<FileId>,
}

/// Hashes the files `jobs` (the first `limit` bytes, `None`: all) and returns one result per job (`None`: the file
/// could not be read or changed its size). `report` gets the bytes read so far; false cancels.
pub(super) fn hash_all(
    files: &Files,
    jobs: &[u32],
    limit: Option<u64>,
    report: &mut dyn FnMut(u64) -> bool,
) -> Result<Vec<Option<Hashed>>, Cancelled> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, MAX_THREADS);
    let threads = threads.min(jobs.len()).max(1);
    let (next, done, stop) = (AtomicUsize::new(0), AtomicU64::new(0), AtomicBool::new(false));
    let ids = limit.is_some() && os::IDS_FROM_HANDLE;
    let mut out: Vec<Option<Hashed>> = vec![None; jobs.len()];
    let caller = std::thread::current();
    std::thread::scope(|s| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut buf = vec![0u8; BUFFER];
                    let mut mine: Vec<(usize, Option<Hashed>)> = Vec::new();
                    while !stop.load(Ordering::Relaxed) {
                        let k = next.fetch_add(1, Ordering::Relaxed);
                        let Some(&i) = jobs.get(k) else { break };
                        let want = limit.map_or(files.entry(i).size, |l| l.min(files.entry(i).size));
                        mine.push((k, hash_file(files.path(i), want, ids, &mut buf, &done, &stop)));
                    }
                    caller.unpark();
                    mine
                })
            })
            .collect();
        while !workers.iter().all(|w| w.is_finished()) {
            if !report(done.load(Ordering::Relaxed)) {
                stop.store(true, Ordering::Relaxed);
            }
            std::thread::park_timeout(POLL);
        }
        for worker in workers {
            for (k, r) in worker.join().unwrap_or_default() {
                out[k] = r;
            }
        }
    });
    if stop.load(Ordering::Relaxed) { Err(Cancelled) } else { Ok(out) }
}

/// The checksum of the first `want` bytes of `path`; `None` when it cannot be read or is shorter now.
fn hash_file(path: &str, want: u64, ids: bool, buf: &mut [u8], done: &AtomicU64, stop: &AtomicBool) -> Option<Hashed> {
    let mut file = File::open(path).ok()?;
    let id = if ids { os::file_id(&file) } else { None };
    let mut hasher = XxHash3_128::new();
    let mut left = want;
    while left > 0 {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        let n = buf.len().min(usize::try_from(left).unwrap_or(usize::MAX));
        let read = match file.read(&mut buf[..n]) {
            Ok(0) => return None,
            Ok(read) => read,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        };
        hasher.write(&buf[..read]);
        left -= read as u64;
        done.fetch_add(read as u64, Ordering::Relaxed);
    }
    Some(Hashed { hash: hasher.finish_128(), id })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::Options;

    #[test]
    fn heads_and_whole_files_hash_apart() {
        let dir = tempfile::tempdir().unwrap();
        let big = HEAD as usize + 10;
        let mut a = vec![7u8; big];
        std::fs::write(dir.path().join("a"), &a).unwrap();
        a[big - 1] = 8;
        std::fs::write(dir.path().join("b"), &a).unwrap();
        let root = dir.path().to_string_lossy().into_owned();
        let files = super::super::walk::walk(&[root], &Options::default(), &mut |_| true).unwrap();
        let jobs: Vec<u32> = (0..files.entries.len() as u32).collect();
        let mut seen = 0;
        let heads = hash_all(&files, &jobs, Some(HEAD), &mut |b| {
            seen = b;
            true
        })
        .unwrap();
        assert_eq!(heads[0].unwrap().hash, heads[1].unwrap().hash, "same first 64 KiB");
        let full = hash_all(&files, &jobs, None, &mut |_| true).unwrap();
        assert_ne!(full[0].unwrap().hash, full[1].unwrap().hash);
        assert!(seen <= 2 * HEAD);
        std::fs::remove_file(dir.path().join("a")).unwrap();
        let again = hash_all(&files, &jobs, None, &mut |_| true).unwrap();
        assert_eq!(again.iter().filter(|h| h.is_none()).count(), 1, "a vanished file has no checksum");
    }
}

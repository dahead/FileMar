//! The last stage: the files of a group (the same size and the same checksum of their first 64 KiB) are compared
//! byte by byte, each with the first file of every class found so far, so only files with exactly the same
//! contents end up together – no checksum collision, accidental or crafted, makes two different files duplicates.
//! This reads every file once (the first file of a class again for each comparison, mostly from the system's
//! cache), as a checksum of the whole file would. Groups are compared on several threads, two files open on each.

use super::Cancelled;
use super::walk::Files;
use std::fs::File;
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

/// Bytes read from each of the two files at a time.
const BLOCK: usize = 1 << 20;
/// Threads comparing at once (as many as read checksums).
const MAX_THREADS: usize = 4;
/// How often the progress is polled.
const POLL: Duration = Duration::from_millis(50);

/// The files of one group with exactly the same contents: positions in the group, only classes of two files or
/// more; and how many of its files could not be read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Split {
    pub classes: Vec<Vec<usize>>,
    pub unreadable: usize,
}

/// Compares the files of every group of `groups` (indices into `files`, all files of a group the same size).
/// `report` gets the bytes compared so far (each file's size once); false cancels.
pub(super) fn split_all(
    files: &Files,
    groups: &[Vec<u32>],
    report: &mut dyn FnMut(u64) -> bool,
) -> Result<Vec<Split>, Cancelled> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, MAX_THREADS);
    let threads = threads.min(groups.len()).max(1);
    let (next, done, stop) = (AtomicUsize::new(0), AtomicU64::new(0), AtomicBool::new(false));
    let mut out: Vec<Split> = vec![Split::default(); groups.len()];
    let caller = std::thread::current();
    std::thread::scope(|s| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut bufs = (vec![0u8; BLOCK], vec![0u8; BLOCK]);
                    let mut mine: Vec<(usize, Split)> = Vec::new();
                    while !stop.load(Ordering::Relaxed) {
                        let k = next.fetch_add(1, Ordering::Relaxed);
                        let Some(group) = groups.get(k) else { break };
                        let paths: Vec<&str> = group.iter().map(|&i| files.path(i)).collect();
                        let size = group.first().map_or(0, |&i| files.entry(i).size);
                        let Some(split) = split(&paths, size, &mut bufs, &done, &stop) else { break };
                        mine.push((k, split));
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
            for (k, split) in worker.join().unwrap_or_default() {
                out[k] = split;
            }
        }
    });
    // The last word: the full count, and a cancel even when the threads finished before the first poll.
    if stop.load(Ordering::Relaxed) || !report(done.load(Ordering::Relaxed)) { Err(Cancelled) } else { Ok(out) }
}

/// What comparing two files found.
enum Compared {
    Same,
    Differ,
    /// The first file (a class's) could not be read whole.
    FirstBroken,
    /// The second file (the one being placed) could not be read whole.
    SecondBroken,
}

/// Splits the files `paths` (all of `size` bytes) into classes with the same bytes. `None` when cancelled.
fn split(
    paths: &[&str],
    size: u64,
    bufs: &mut (Vec<u8>, Vec<u8>),
    done: &AtomicU64,
    stop: &AtomicBool,
) -> Option<Split> {
    let mut classes: Vec<Vec<usize>> = Vec::new();
    let mut unreadable = 0;
    for k in 0..paths.len() {
        let mut credited = 0u64;
        let mut c = 0;
        let placed = loop {
            let Some(class) = classes.get_mut(c) else { break false };
            match compare(paths[class[0]], paths[k], size, bufs, &mut credited, done, stop) {
                Compared::Same => {
                    class.push(k);
                    break true;
                }
                Compared::Differ => c += 1,
                Compared::SecondBroken => {
                    unreadable += 1;
                    break true;
                }
                Compared::FirstBroken => {
                    // The class's first file went away: the next one stands for the class (it compared equal).
                    unreadable += 1;
                    class.remove(0);
                    if class.is_empty() {
                        classes.remove(c);
                    }
                }
            }
        };
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        if !placed {
            if readable(paths[k], size) {
                classes.push(vec![k]);
            } else {
                unreadable += 1;
            }
        }
        done.fetch_add(size - credited.min(size), Ordering::Relaxed);
    }
    classes.retain(|c| c.len() > 1);
    Some(Split { classes, unreadable })
}

/// Whether `path` can be opened and still has `size` bytes (a class's first file is read when compared).
fn readable(path: &str, size: u64) -> bool {
    File::open(path).and_then(|f| f.metadata()).is_ok_and(|m| m.len() == size)
}

/// Compares the first `size` bytes of `first` and `second`. The bytes read of `second` count as progress, at most
/// `size` per file (`credited`); a file that is longer now differs, one that is shorter cannot be read whole.
fn compare(
    first: &str,
    second: &str,
    size: u64,
    (a, b): &mut (Vec<u8>, Vec<u8>),
    credited: &mut u64,
    done: &AtomicU64,
    stop: &AtomicBool,
) -> Compared {
    let Ok(mut fa) = File::open(first) else { return Compared::FirstBroken };
    let Ok(mut fb) = File::open(second) else { return Compared::SecondBroken };
    let mut left = size;
    while left > 0 {
        if stop.load(Ordering::Relaxed) {
            return Compared::Differ;
        }
        let n = BLOCK.min(usize::try_from(left).unwrap_or(BLOCK));
        if !fill(&mut fa, &mut a[..n]) {
            return Compared::FirstBroken;
        }
        if !fill(&mut fb, &mut b[..n]) {
            return Compared::SecondBroken;
        }
        let add = (n as u64).min(size - *credited);
        *credited += add;
        done.fetch_add(add, Ordering::Relaxed);
        if a[..n] != b[..n] {
            return Compared::Differ;
        }
        left -= n as u64;
    }
    // A file that grew since the walk is not the same.
    let mut probe = [0u8; 1];
    match (fa.read(&mut probe), fb.read(&mut probe)) {
        (Ok(0), Ok(0)) => Compared::Same,
        _ => Compared::Differ,
    }
}

/// Reads exactly `buf.len()` bytes; false at the end of the file or on an error.
fn fill(file: &mut File, buf: &mut [u8]) -> bool {
    file.read_exact(buf).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(paths: &[&str], size: u64) -> Split {
        let mut bufs = (vec![0u8; BLOCK], vec![0u8; BLOCK]);
        split(paths, size, &mut bufs, &AtomicU64::new(0), &AtomicBool::new(false)).unwrap()
    }

    #[test]
    fn split_separates_files_that_differ_in_one_byte() {
        let dir = tempfile::tempdir().unwrap();
        let size = BLOCK as u64 + 64 * 1024;
        let data = vec![1u8; size as usize];
        let mut other = data.clone();
        other[(size - 1) as usize] = 2;
        let path = |n: &str| dir.path().join(n).to_string_lossy().into_owned();
        for (name, bytes) in [("a", &data), ("b", &other), ("c", &data), ("d", &other), ("e", &other)] {
            std::fs::write(path(name), bytes).unwrap();
        }
        let names = [path("gone"), path("a"), path("b"), path("c"), path("d"), path("e")];
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        assert_eq!(run(&refs, size), Split { classes: vec![vec![1, 3], vec![2, 4, 5]], unreadable: 1 });
        assert!(run(&refs[1..3], size).classes.is_empty());
    }

    #[test]
    fn a_grown_file_differs() {
        let dir = tempfile::tempdir().unwrap();
        let path = |n: &str| dir.path().join(n).to_string_lossy().into_owned();
        std::fs::write(path("a"), b"0123456789").unwrap();
        std::fs::write(path("b"), b"0123456789 and more").unwrap();
        let names = [path("a"), path("b")];
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        assert!(run(&refs, 10).classes.is_empty());
    }
}

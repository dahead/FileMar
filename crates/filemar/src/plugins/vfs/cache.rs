//! filemar's private copies of entries of virtual file systems, fetched whole through their streams into this
//! process' temporary folder (gone when filemar exits). A copy is known by the entry's address, size and time of
//! the last change as its plugin states them: asked again with the same three, it is not fetched again; an entry
//! whose plugin states no size or no time is fetched every time. Lists that ask for the same entry while it is
//! fetched wait for that one fetch. The copies together stay below [`BUDGET`]: the ones unused longest go first.

use super::stream::{Reader, StreamError};
use std::collections::HashMap;
use std::io::{self, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

/// Bytes the kept copies take together at most (one larger copy is still kept while it is used).
const BUDGET: u64 = 512 << 20;
/// The name of a copy's file in its folder.
const FILE: &str = "data";

/// A fetched entry: its copy lives as long as this does.
#[derive(Debug)]
pub struct Fetched {
    dir: PathBuf,
    pub bytes: u64,
}

impl Fetched {
    /// The local file with the entry's contents.
    pub fn file(&self) -> PathBuf {
        self.dir.join(FILE)
    }

    /// Up to `length` bytes from `offset` and whether the entry ends with them.
    pub fn read(&self, offset: u64, length: u64) -> io::Result<(Vec<u8>, bool)> {
        let mut file = std::fs::File::open(self.file())?;
        file.seek(SeekFrom::Start(offset))?;
        let mut bytes = Vec::new();
        file.take(length).read_to_end(&mut bytes)?;
        let end = offset + bytes.len() as u64 >= self.bytes;
        Ok((bytes, end))
    }
}

impl Drop for Fetched {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Size and time of the last change of the entry a copy was made of.
type Version = (u64, i64);

/// A fetch that runs: who else wants the entry waits for its outcome.
#[derive(Default)]
struct Running {
    outcome: Mutex<Option<Result<Arc<Fetched>, StreamError>>>,
    done: Condvar,
}

enum Slot {
    Fetching(Arc<Running>),
    Ready { version: Version, copy: Arc<Fetched>, used: u64 },
}

#[derive(Default)]
struct Cache {
    /// By the entry's address.
    slots: HashMap<String, Slot>,
    /// Counts the uses, for "unused longest".
    clock: u64,
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Cache) -> R) -> R {
    f(CACHE.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(Cache::default))
}

impl Cache {
    /// Drops the copies unused longest that nobody holds until the rest fits the budget; `keep` stays.
    fn trim(&mut self, keep: &str) {
        loop {
            let ready = self.slots.iter().filter_map(|(address, slot)| match slot {
                Slot::Ready { copy, used, .. } => Some((address, copy, *used)),
                Slot::Fetching(_) => None,
            });
            let total: u64 = ready.clone().map(|(_, copy, _)| copy.bytes).sum();
            if total <= BUDGET {
                return;
            }
            let idle = ready.filter(|(address, copy, _)| *address != keep && Arc::strong_count(copy) == 1);
            let Some(oldest) = idle.min_by_key(|&(_, _, used)| used).map(|(address, _, _)| address.clone()) else {
                return;
            };
            self.slots.remove(&oldest);
        }
    }
}

/// What to do about an entry asked for.
enum Plan {
    Have(Arc<Fetched>),
    Wait(Arc<Running>),
    Fetch(Arc<Running>),
}

/// The copy of the entry `path`, fetched now unless filemar has it in the version its plugin states. `stop` ends
/// the wait (and the fetch, when this caller runs it); `stall`: the longest silence of the plugin waited out.
pub fn fetch(path: &Path, stop: &dyn Fn() -> bool, stall: Option<Duration>) -> Result<Arc<Fetched>, StreamError> {
    let address = path.to_str().ok_or_else(|| StreamError::NotRunning(String::new()))?;
    let stat = super::stream::stat(path, stop)?;
    let Some(version) = stat.size().zip(stat.modified()) else {
        return download(path, stop, stall).map(Arc::new);
    };
    loop {
        let plan = with(|cache| {
            cache.clock += 1;
            let clock = cache.clock;
            match cache.slots.get_mut(address) {
                Some(Slot::Ready { version: have, copy, used }) if *have == version => {
                    *used = clock;
                    return Plan::Have(copy.clone());
                }
                Some(Slot::Fetching(running)) => return Plan::Wait(running.clone()),
                _ => {}
            }
            let running = Arc::new(Running::default());
            cache.slots.insert(address.to_owned(), Slot::Fetching(running.clone()));
            Plan::Fetch(running)
        });
        match plan {
            Plan::Have(copy) => return Ok(copy),
            Plan::Wait(running) => match wait(&running, stop)? {
                // Its caller left: this one fetches the entry itself.
                Err(StreamError::Stopped) => {}
                outcome => return outcome,
            },
            Plan::Fetch(running) => {
                let outcome = download(path, stop, stall).map(Arc::new);
                with(|cache| {
                    match &outcome {
                        Ok(copy) => {
                            let slot = Slot::Ready { version, copy: copy.clone(), used: cache.clock };
                            cache.slots.insert(address.to_owned(), slot);
                            cache.trim(address);
                        }
                        Err(_) => {
                            cache.slots.remove(address);
                        }
                    }
                    *running.outcome.lock().unwrap_or_else(PoisonError::into_inner) = Some(outcome.clone());
                });
                running.done.notify_all();
                return outcome;
            }
        }
    }
}

/// The outcome of a fetch another caller runs; `Err` when `stop` became true first.
fn wait(running: &Running, stop: &dyn Fn() -> bool) -> Result<Result<Arc<Fetched>, StreamError>, StreamError> {
    let mut outcome = running.outcome.lock().unwrap_or_else(PoisonError::into_inner);
    loop {
        if let Some(outcome) = outcome.as_ref() {
            return Ok(outcome.clone());
        }
        if stop() {
            return Err(StreamError::Stopped);
        }
        let poll = Duration::from_millis(50);
        outcome = running.done.wait_timeout(outcome, poll).unwrap_or_else(PoisonError::into_inner).0;
    }
}

/// Reads the whole entry into a new folder of the temporary folder.
fn download(path: &Path, stop: &dyn Fn() -> bool, stall: Option<Duration>) -> Result<Fetched, StreamError> {
    let failed = |e: io::Error| StreamError::Failed(e.to_string());
    let mut reader = Reader::open(path, 0, || false)?.stall(stall);
    let dir = filemar_platform::temp::subfolder("vfs").map_err(failed)?;
    std::fs::create_dir_all(&dir).map_err(failed)?;
    // From here on the folder goes with `copy`, also when the fetch fails.
    let mut copy = Fetched { dir, bytes: 0 };
    let mut file = std::fs::File::create(copy.file()).map_err(failed)?;
    while let Some(chunk) = reader.next_chunk_unless(stop)? {
        file.write_all(&chunk).map_err(failed)?;
        copy.bytes += chunk.len() as u64;
    }
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copy(bytes: u64) -> Arc<Fetched> {
        Arc::new(Fetched { dir: PathBuf::from("/nonexistent/filemar-cache-test"), bytes })
    }

    #[test]
    fn the_copies_unused_longest_go_first_and_held_ones_stay() {
        let mut cache = Cache::default();
        let held = copy(BUDGET / 2);
        let mut add = |address: &str, copy: Arc<Fetched>, used| {
            cache.slots.insert(address.to_owned(), Slot::Ready { version: (0, 0), copy, used });
        };
        add("held", held.clone(), 1);
        add("old", copy(BUDGET / 2), 2);
        add("newer", copy(BUDGET / 2), 3);
        add("new", copy(BUDGET / 2), 4);
        cache.trim("new");
        let mut left: Vec<&str> = cache.slots.keys().map(String::as_str).collect();
        left.sort_unstable();
        assert_eq!(left, ["held", "new"]);
        drop(held);
    }
}

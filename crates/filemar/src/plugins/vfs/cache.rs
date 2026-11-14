//! filemar's private copies of entries of virtual file systems, read through their streams into this process'
//! temporary folder (gone when filemar exits). A copy grows from the entry's start only as far as somebody asks:
//! a range near the start costs that start, not the whole entry ([`range`]); [`fetch`] reads it to its end. A copy
//! is known by the entry's address, size and time of the last change as its plugin states them: asked again with
//! the same three, it goes on where it stopped; an entry whose plugin states no size or no time is read anew every
//! time. Callers that want the same entry share its one copy and its one stream. The copies together stay below
//! [`BUDGET`]: the ones unused longest go first.

use super::stream::{Reader, StreamError};
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// Bytes the kept copies take together at most (one larger copy is still kept while it is used).
const BUDGET: u64 = 512 << 20;
/// The name of a copy's file in its folder.
const FILE: &str = "data";
/// How often a caller waiting for another one's read looks whether it should still wait.
const POLL: Duration = Duration::from_millis(50);

/// The copy of an entry – whole, or its start; it lives as long as this does.
pub struct Fetched {
    path: PathBuf,
    dir: PathBuf,
    state: Mutex<State>,
    grown: Condvar,
}

#[derive(Default)]
struct State {
    /// Bytes of the entry in the file, from its start.
    bytes: u64,
    /// The entry ends there.
    whole: bool,
    /// A caller reads on right now; the others wait for it.
    growing: bool,
    /// The stream and the file, between two callers that read on.
    stream: Option<(Reader, File)>,
    /// Reading on failed, or its caller left: this copy stays as short as it is.
    broken: Option<StreamError>,
}

impl std::fmt::Debug for Fetched {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Fetched").field("path", &self.path).field("bytes", &self.bytes()).finish()
    }
}

impl Fetched {
    fn new(path: &Path) -> io::Result<Fetched> {
        let dir = filemar_platform::temp::subfolder("vfs")?;
        let (state, grown) = (Mutex::default(), Condvar::new());
        Ok(Fetched { path: path.to_owned(), dir, state, grown })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The local file with the entry's contents: all of them after [`fetch`].
    pub fn file(&self) -> PathBuf {
        self.dir.join(FILE)
    }

    /// Bytes of the entry the copy holds.
    pub fn bytes(&self) -> u64 {
        self.state().bytes
    }

    /// Up to `length` bytes from `offset` and whether the entry ends with them; the copy reads on first where it
    /// is too short. `stop` ends the wait.
    pub fn read(&self, offset: u64, length: u64, stop: &dyn Fn() -> bool) -> Result<(Vec<u8>, bool), StreamError> {
        let (have, whole) = self.grow(offset.saturating_add(length), stop, &|_| {})?;
        let failed = |e: io::Error| StreamError::Failed(e.to_string());
        let mut bytes = Vec::new();
        if offset < have {
            let mut file = File::open(self.file()).map_err(failed)?;
            file.seek(SeekFrom::Start(offset)).map_err(failed)?;
            file.take(length.min(have - offset)).read_to_end(&mut bytes).map_err(failed)?;
        }
        Ok((bytes, whole && offset.saturating_add(length) >= have))
    }

    /// Reads on until the copy holds `upto` bytes or the entry ends: the bytes it holds then, and whether the
    /// entry ends with them. One caller reads on at a time; the others wait for what it brings. `report` hears the
    /// bytes the copy holds as it grows.
    fn grow(&self, upto: u64, stop: &dyn Fn() -> bool, report: &dyn Fn(u64)) -> Result<(u64, bool), StreamError> {
        let mut state = self.state();
        let stream = loop {
            report(state.bytes);
            if state.whole || state.bytes >= upto {
                return Ok((state.bytes, state.whole));
            }
            if let Some(why) = &state.broken {
                return Err(why.clone());
            }
            if !state.growing {
                state.growing = true;
                break state.stream.take();
            }
            if stop() {
                return Err(StreamError::Stopped);
            }
            state = self.grown.wait_timeout(state, POLL).unwrap_or_else(PoisonError::into_inner).0;
        };
        drop(state);
        let outcome = self.read_on(stream, upto, stop, report);
        let mut state = self.state();
        state.growing = false;
        let result = match outcome {
            Ok(stream) => {
                state.whole = stream.is_none();
                state.stream = stream;
                Ok((state.bytes, state.whole))
            }
            Err(why) => {
                state.broken = Some(why.clone());
                Err(why)
            }
        };
        drop(state);
        self.grown.notify_all();
        result
    }

    /// Appends chunks of the entry until the copy holds `upto` bytes; `None`: the entry ended.
    fn read_on(
        &self,
        stream: Option<(Reader, File)>,
        upto: u64,
        stop: &dyn Fn() -> bool,
        report: &dyn Fn(u64),
    ) -> Result<Option<(Reader, File)>, StreamError> {
        let failed = |e: io::Error| StreamError::Failed(e.to_string());
        let (mut reader, mut file) = match stream {
            Some(stream) => stream,
            None => {
                let reader = Reader::open(&self.path, 0, || false)?;
                std::fs::create_dir_all(&self.dir).map_err(failed)?;
                (reader, File::create(self.file()).map_err(failed)?)
            }
        };
        loop {
            let Some(chunk) = reader.next_chunk_unless(stop)? else { return Ok(None) };
            file.write_all(&chunk).map_err(failed)?;
            let mut state = self.state();
            state.bytes += chunk.len() as u64;
            let (enough, bytes) = (state.bytes >= upto, state.bytes);
            drop(state);
            report(bytes);
            self.grown.notify_all();
            if enough {
                return Ok(Some((reader, file)));
            }
        }
    }

    fn broken(&self) -> bool {
        self.state().broken.is_some()
    }
}

impl Drop for Fetched {
    fn drop(&mut self) {
        // The stream first: its file is in the folder.
        drop(self.state().stream.take());
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Size and time of the last change of the entry a copy was made of.
type Version = u64;

struct Slot {
    version: Version,
    copy: Arc<Fetched>,
    /// Counts the uses, for "unused longest".
    used: u64,
}

#[derive(Default)]
struct Cache {
    /// By the entry's address.
    slots: HashMap<String, Slot>,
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
            let total: u64 = self.slots.values().map(|slot| slot.copy.bytes()).sum();
            if total <= BUDGET {
                return;
            }
            let idle =
                self.slots.iter().filter(|(address, slot)| *address != keep && Arc::strong_count(&slot.copy) == 1);
            let Some(oldest) = idle.min_by_key(|(_, slot)| slot.used).map(|(address, _)| address.clone()) else {
                return;
            };
            self.slots.remove(&oldest);
        }
    }
}

/// The copy of the entry `path` in the version its plugin states now: the one filemar has, or a new, empty one.
fn copy_of(path: &Path, stop: &dyn Fn() -> bool) -> Result<Arc<Fetched>, StreamError> {
    let address = path.to_str().ok_or_else(|| StreamError::NotRunning(String::new()))?;
    let stat = super::stream::stat(path, stop)?;
    let fresh = || Fetched::new(path).map(Arc::new).map_err(|e| StreamError::Failed(e.to_string()));
    let Some(version) = stat.version() else { return fresh() };
    let have = with(|cache| {
        cache.clock += 1;
        let clock = cache.clock;
        let slot = cache.slots.get_mut(address).filter(|slot| slot.version == version && !slot.copy.broken())?;
        slot.used = clock;
        Some(slot.copy.clone())
    });
    if let Some(copy) = have {
        return Ok(copy);
    }
    let copy = fresh()?;
    with(|cache| {
        let used = cache.clock;
        // Two callers may get here at once: the first one's copy is the one both use.
        let slot = cache.slots.entry(address.to_owned()).or_insert_with(|| Slot { version, copy: copy.clone(), used });
        if slot.version != version || slot.copy.broken() {
            *slot = Slot { version, copy: copy.clone(), used };
        }
        Ok(slot.copy.clone())
    })
}

/// Reads `copy` on as `grow` says, then keeps the copies within the budget. A copy whose reading another caller
/// gave up is no use to this one: `None`, try a new copy.
fn used<R>(
    path: &Path,
    copy: &Fetched,
    stop: &dyn Fn() -> bool,
    grow: impl FnOnce() -> Result<R, StreamError>,
) -> Option<Result<R, StreamError>> {
    let outcome = grow();
    let address = path.to_str().unwrap_or_default();
    with(|cache| {
        if copy.broken() && cache.slots.get(address).is_some_and(|slot| std::ptr::eq(&*slot.copy, copy)) {
            cache.slots.remove(address);
        }
        cache.trim(address);
    });
    match outcome {
        Err(StreamError::Stopped) if !stop() => None,
        outcome => Some(outcome),
    }
}

/// The whole entry `path` as a local file. `stop` ends the wait (and the reading, when this caller does it).
pub fn fetch(path: &Path, stop: &dyn Fn() -> bool) -> Result<Arc<Fetched>, StreamError> {
    fetch_reporting(path, stop, &|_| {})
}

/// [`fetch`], telling `report` how many bytes the copy holds as it grows.
pub fn fetch_reporting(
    path: &Path,
    stop: &dyn Fn() -> bool,
    report: &dyn Fn(u64),
) -> Result<Arc<Fetched>, StreamError> {
    loop {
        let copy = copy_of(path, stop)?;
        if let Some(outcome) = used(path, &copy, stop, || copy.grow(u64::MAX, stop, report)) {
            return outcome.map(|_| copy);
        }
    }
}

/// Up to `length` bytes from `offset` of the entry `path` and whether it ends with them, read from its copy,
/// which grows as far as the range needs.
pub fn range(path: &Path, offset: u64, length: u64, stop: &dyn Fn() -> bool) -> Result<(Vec<u8>, bool), StreamError> {
    loop {
        let copy = copy_of(path, stop)?;
        if let Some(outcome) = used(path, &copy, stop, || copy.read(offset, length, stop)) {
            return outcome;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::stream::Target;
    use super::*;
    use filemar_plugin_api::abi::CAN_READ;

    fn copy(bytes: u64) -> Arc<Fetched> {
        let dir = PathBuf::from("/nonexistent/filemar-cache-test");
        let state = Mutex::new(State { bytes, whole: true, ..State::default() });
        Arc::new(Fetched { path: PathBuf::new(), dir, state, grown: Condvar::new() })
    }

    #[test]
    fn the_copies_unused_longest_go_first_and_held_ones_stay() {
        let mut cache = Cache::default();
        let held = copy(BUDGET / 2);
        let mut add = |address: &str, copy: Arc<Fetched>, used| {
            cache.slots.insert(address.to_owned(), Slot { version: 0, copy, used });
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

    /// A copy in a folder of its own over the test file system `memory`, whose level cannot seek.
    fn over(memory: &super::super::stream::testing::Memory, dir: &Path) -> Fetched {
        let reader = Reader::over(Target::with(Box::new(memory.clone()), CAN_READ), 0, Box::new(|| false)).unwrap();
        let file = File::create(dir.join(FILE)).unwrap();
        let state = Mutex::new(State { stream: Some((reader.chunk_size(1000), file)), ..State::default() });
        Fetched { path: PathBuf::new(), dir: dir.to_owned(), state, grown: Condvar::new() }
    }

    #[test]
    fn a_range_reads_only_as_far_as_it_needs_and_the_next_one_goes_on() {
        use super::super::stream::testing::{Memory, pattern};
        let memory = Memory::holding(pattern(10_000));
        let dir = tempfile::tempdir().unwrap();
        let copy = over(&memory, dir.path());
        let never = || false;
        assert_eq!(copy.read(100, 50, &never).unwrap(), (pattern(10_000)[100..150].to_vec(), false));
        assert_eq!(copy.bytes(), 1000, "one chunk, not the entry");
        assert_eq!(copy.read(900, 50, &never).unwrap().0, pattern(10_000)[900..950]);
        assert_eq!(copy.bytes(), 1000, "nothing read again");
        assert_eq!(copy.read(2500, 100, &never).unwrap().0, pattern(10_000)[2500..2600]);
        assert_eq!(copy.bytes(), 3000);
        assert_eq!(copy.read(9990, 100, &never).unwrap(), (pattern(10_000)[9990..].to_vec(), true));
        assert_eq!(copy.read(20_000, 10, &never).unwrap(), (Vec::new(), true));
        assert_eq!(std::fs::read(copy.file()).unwrap(), pattern(10_000));
    }

    #[test]
    fn a_copy_whose_reading_was_given_up_stays_broken() {
        use super::super::stream::testing::{Memory, pattern};
        let memory = Memory::holding(pattern(10_000));
        let dir = tempfile::tempdir().unwrap();
        let copy = over(&memory, dir.path());
        assert_eq!(copy.read(5000, 10, &|| true), Err(StreamError::Stopped));
        assert!(copy.broken());
        assert_eq!(copy.read(0, 10, &|| false), Err(StreamError::Stopped));
    }
}

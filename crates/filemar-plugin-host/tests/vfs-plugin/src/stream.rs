//! 26.4: the contents of entries. Two more levels of the in-memory file system `memfs://`:
//!
//! - `data` (profile `data`: Name, Size; read, write, seek): `blob.bin` (3 MiB and 123 bytes of [`byte`]),
//!   `small.txt` ("hello stream\n"), `slow.bin` (a read answers after 5 s from a thread, or logs `cancelled read`
//!   when filemar cancels it first), `speed.bin` (256 MiB, each MiB the same block of [`byte`]) and whatever was
//!   written: the bytes of a write are staged until its last write commits them (`finished <id> <bytes>` in
//!   `events.txt`) or a discard drops them (`discarded <id>`). Writes to `sink.bin` are counted and dropped.
//! - `tape` (profile `tape`: Name, Size; read only, no seek): `reel.bin` (2.5 MiB of [`byte`]), whose reads must
//!   come in order from 0, else they fail.
//!
//! Every read but those of `speed.bin` is logged as `read <id> <offset>`, every stat as `stat <id>`.
//!
//! The command `hostread` checks `Host::read` from a thread and writes one line per check to `read-result.txt`: a
//! real file read in chunks, one of the plugin's own entries at an offset, an entry of the level that cannot seek
//! at an offset (filemar fetches it whole first), a missing file, an entry of a level without capabilities, and –
//! from the plugin's own call – one of its own entries, which fails at once.

use crate::fs::{FOLDER, log};
use filemar_plugin_api::abi::FmStatus;
use filemar_plugin_api::{Entry, Error, Host, Profile, ProvideReason, ProvideRequest, Provided};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

const MIB: u64 = 1 << 20;
const BLOB: u64 = 3 * MIB + 123;
const REEL: u64 = 5 * MIB / 2;
const SPEED: u64 = 256 * MIB;
const SMALL: &[u8] = b"hello stream\n";
const RESULT: &str = "read-result.txt";

/// Committed and staged entries of `data` by id.
static WRITTEN: Mutex<BTreeMap<String, Vec<u8>>> = Mutex::new(BTreeMap::new());
static STAGED: Mutex<BTreeMap<String, Vec<u8>>> = Mutex::new(BTreeMap::new());
/// Where the next read of the reel must start.
static REEL_AT: AtomicU64 = AtomicU64::new(0);
/// The job of the running read of `slow.bin` (0: none).
static SLOW_JOB: AtomicU64 = AtomicU64::new(0);

/// The byte at `i` of the generated entries.
pub fn byte(i: u64) -> u8 {
    (i * 31 + i / 251) as u8
}

fn bytes(range: std::ops::Range<u64>) -> Vec<u8> {
    range.map(byte).collect()
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn register(host: &Host) -> Result<(), Error> {
    let columns = ["name", "size"];
    let data = Profile {
        id: "data",
        columns: &columns,
        can_read: true,
        can_write: true,
        can_seek: true,
        ..Profile::default()
    };
    host.register_profile(&data)?;
    host.register_profile(&Profile { id: "tape", columns: &columns, can_read: true, ..Profile::default() })
}

/// The profile of the levels of this file; `None` for the others.
pub fn profile(segments: &[&str]) -> Option<&'static str> {
    match segments {
        ["data"] => Some("data"),
        ["tape"] => Some("tape"),
        _ => None,
    }
}

fn file(id: &str, size: u64) -> Entry {
    Entry { size: Some(size), modified: Some(1_700_000_000), ..Entry::file(id) }
}

/// The size of the entry `id` of `data`.
fn data_size(id: &str) -> Option<u64> {
    match id {
        "blob.bin" => Some(BLOB),
        "small.txt" => Some(SMALL.len() as u64),
        "slow.bin" => Some(10),
        "speed.bin" => Some(SPEED),
        id => lock(&WRITTEN).get(id).map(|bytes| bytes.len() as u64),
    }
}

/// The entries of the levels of this file; `None` for the others.
pub fn entries(segments: &[&str]) -> Option<Vec<Entry>> {
    match segments {
        ["data"] => {
            let fixed = ["blob.bin", "small.txt", "slow.bin", "speed.bin"];
            let written: Vec<String> = lock(&WRITTEN).keys().cloned().collect();
            let ids = fixed.iter().map(|id| (*id).to_owned()).chain(written);
            Some(ids.filter_map(|id| data_size(&id).map(|size| file(&id, size))).collect())
        }
        ["tape"] => Some(vec![file("reel.bin", REEL)]),
        _ => None,
    }
}

/// Answers the stream requests; `None` for the others.
pub fn provide(host: &Host, request: &ProvideRequest<'_>) -> Option<Provided> {
    let reason =
        request.reason.filter(|r| matches!(r, ProvideReason::Stat | ProvideReason::Read | ProvideReason::Write))?;
    let error = |text: &str| Some(Provided::Error(text.to_owned()));
    let (level, id) = match request.segments.as_slice() {
        [level @ ("data" | "tape"), id] => (*level, *id),
        _ => return error("No such entry"),
    };
    match reason {
        ProvideReason::Stat => {
            log(host, &format!("stat {id}"));
            let size = if level == "tape" { (id == "reel.bin").then_some(REEL) } else { data_size(id) };
            size.map_or_else(|| error("No such entry"), |size| Some(Provided::Entries(vec![file(id, size)])))
        }
        ProvideReason::Read => Some(read(host, level, id, request)),
        ProvideReason::Write if level == "data" => Some(write(host, id, request)),
        _ => error("This level cannot be written"),
    }
}

/// `length` bytes from `offset` of an entry of `size` bytes made by `at`, and whether it ends with them.
fn slice(size: u64, offset: u64, length: u64, at: impl Fn(std::ops::Range<u64>) -> Vec<u8>) -> Provided {
    let start = offset.min(size);
    let stop = start.saturating_add(length).min(size);
    Provided::Bytes { bytes: at(start..stop), end: stop == size }
}

fn read(host: &Host, level: &str, id: &str, request: &ProvideRequest<'_>) -> Provided {
    let (offset, length) = (request.offset, request.length);
    if id != "speed.bin" {
        log(host, &format!("read {id} {offset}"));
    }
    match (level, id) {
        ("tape", "reel.bin") => {
            let expected = if offset == 0 { 0 } else { REEL_AT.load(Ordering::Relaxed) };
            if offset != expected {
                return Provided::Error(format!("the reel is at {expected}, not at {offset}"));
            }
            let answer = slice(REEL, offset, length, bytes);
            if let Provided::Bytes { bytes, .. } = &answer {
                REEL_AT.store(offset + bytes.len() as u64, Ordering::Relaxed);
            }
            answer
        }
        ("data", "blob.bin") => slice(BLOB, offset, length, bytes),
        ("data", "small.txt") => {
            slice(SMALL.len() as u64, offset, length, |r| SMALL[r.start as usize..r.end as usize].to_vec())
        }
        ("data", "speed.bin") => {
            static BLOCK: OnceLock<Vec<u8>> = OnceLock::new();
            let block = BLOCK.get_or_init(|| bytes(0..MIB));
            slice(SPEED, offset, length, |r| {
                let mut out = Vec::with_capacity((r.end - r.start) as usize);
                let mut at = r.start;
                while at < r.end {
                    let from = (at % MIB) as usize;
                    let take = (MIB as usize - from).min((r.end - at) as usize);
                    out.extend_from_slice(&block[from..from + take]);
                    at += take as u64;
                }
                out
            })
        }
        ("data", "slow.bin") => {
            let (host, job) = (*host, request.job);
            SLOW_JOB.store(job, Ordering::Relaxed);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(5));
                let _ = host.job_answer(job, &Provided::Bytes { bytes: vec![0; 10], end: true }, true);
            });
            Provided::Pending
        }
        ("data", id) => match lock(&WRITTEN).get(id) {
            Some(held) => slice(held.len() as u64, offset, length, |r| held[r.start as usize..r.end as usize].to_vec()),
            None => Provided::Error("No such entry".into()),
        },
        _ => Provided::Error("No such entry".into()),
    }
}

fn write(host: &Host, id: &str, request: &ProvideRequest<'_>) -> Provided {
    let flags = request.write;
    if flags.discard {
        lock(&STAGED).remove(id);
        log(host, &format!("discarded {id}"));
        return Provided::Saved;
    }
    if id == "sink.bin" {
        return Provided::Saved;
    }
    let mut staged = lock(&STAGED);
    let mut written = lock(&WRITTEN);
    if !staged.contains_key(id) {
        let held = written.get(id).cloned();
        if held.is_none() && !flags.create {
            return Provided::Error("No such entry".into());
        }
        staged.insert(id.to_owned(), held.unwrap_or_default());
    }
    let Some(entry) = staged.get_mut(id) else { return Provided::Error("No such entry".into()) };
    let (start, stop) = (request.offset as usize, request.offset as usize + request.bytes.len());
    if flags.truncate || entry.len() < stop {
        entry.resize(stop, 0);
    }
    entry[start..stop].copy_from_slice(request.bytes);
    if flags.finish
        && let Some(done) = staged.remove(id)
    {
        log(host, &format!("finished {id} {}", done.len()));
        written.insert(id.to_owned(), done);
    }
    Provided::Saved
}

/// filemar cancelled a job: the slow read logs it.
pub fn cancelled(host: &Host, job: u64) {
    if job == SLOW_JOB.load(Ordering::Relaxed) {
        log(host, "cancelled read");
    }
}

/// The command `hostread`.
pub fn host_read(host: &Host) {
    let own = host.entries_path(FOLDER, &["data", "blob.bin"]).unwrap_or_default();
    // From the thread of the plugin's calls nobody could answer: `DEADLOCK` at once.
    let started = std::time::Instant::now();
    let in_call = host.read(&own, 0, 10);
    let mut lines = vec![format!(
        "own in a call: {}",
        if in_call == Err(Error(FmStatus::DEADLOCK)) && started.elapsed() < Duration::from_secs(1) {
            "ok"
        } else {
            "wrong"
        }
    )];
    let host = *host;
    std::thread::spawn(move || {
        let mut check = |what: &str, ok: Result<bool, Error>| {
            lines.push(match ok {
                Ok(true) => format!("{what}: ok"),
                Ok(false) => format!("{what}: wrong bytes"),
                Err(e) => format!("{what}: {e}"),
            });
        };
        let probe = host.storage_dir().join("probe.bin");
        let _ = std::fs::write(&probe, bytes(0..200_000));
        let whole = (|| {
            let (path, mut all) = (probe.to_string_lossy(), Vec::new());
            loop {
                let (chunk, end) = host.read(&path, all.len() as u64, 65_536)?;
                all.extend_from_slice(&chunk);
                if end || chunk.is_empty() {
                    return Ok(all == bytes(0..200_000));
                }
            }
        })();
        check("real file", whole);
        check("own entry", host.read(&own, 1_000_000, 5000).map(|(b, end)| b == bytes(1_000_000..1_005_000) && !end));
        check("own entry's end", host.read(&own, BLOB - 3, 100).map(|(b, end)| b == bytes(BLOB - 3..BLOB) && end));
        let reel = host.entries_path(FOLDER, &["tape", "reel.bin"]).unwrap_or_default();
        check("no seek", host.read(&reel, 2_000_000, 1000).map(|(b, _)| b == bytes(2_000_000..2_001_000)));
        let status = |result: Result<(Vec<u8>, bool), Error>, want: FmStatus| Ok(result == Err(Error(want)));
        let missing = host.storage_dir().join("no-such-file");
        check("missing file", status(host.read(&missing.to_string_lossy(), 0, 10), FmStatus::NOT_FOUND));
        let plain = host.entries_path(FOLDER, &["docs", "a.txt"]).unwrap_or_default();
        check("no capabilities", status(host.read(&plain, 0, 10), FmStatus::UNSUPPORTED));
        let _ = std::fs::write(host.storage_dir().join(RESULT), lines.join("\n"));
    });
}

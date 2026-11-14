//! 26.4: what nodes hold. Two more containers of the root `mem`:
//!
//! - `data` (profile `sized`: Size; nodes of the type `data-file`: read, write, seek): `blob.bin` (3 MiB and 123
//!   bytes of [`byte`]), `small.txt` ("hello stream\n"), `slow.bin` (a read answers after 5 s from a thread, or
//!   logs `cancelled read` when filemar cancels it first), `speed.bin` (256 MiB, each MiB the same block of
//!   [`byte`]) and whatever was written: the bytes of a write are staged until its last write commits them
//!   (`finished <id> <bytes>` in `events.txt`) or a discard drops them (`discarded <id>`). Writes to `sink.bin`
//!   are counted and dropped.
//! - `tape` (profile `sized`; nodes of the type `reel`: read only, no seek): `reel.bin` (2.5 MiB of [`byte`]),
//!   whose reads must come in order from 0, else they fail.
//!
//! Every read but those of `speed.bin` is logged as `read <id> <offset>`, every stat as `stat <id>`.
//!
//! The command `hostread` checks `Host::read` from a thread and writes one line per check to `read-result.txt`: a
//! real file read in chunks, one of the plugin's own nodes at an offset, a node that cannot seek at an offset
//! (filemar fetches it whole first), a missing file, a node whose type has no capabilities, and – from the
//! plugin's own call – one of its own nodes, which fails at once.

use crate::fs::{log, path};
use filemar_plugin_api::abi::FmStatus;
use filemar_plugin_api::files::{self, SIZE};
use filemar_plugin_api::{Answer, Bytes, Error, Host, Node, NodeType, Profile, ReadRequest, StatRequest, WriteRequest};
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

/// Committed and staged nodes of `data` by id.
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

const DATA_FILE: &str = "data-file";
const REEL_FILE: &str = "reel";

pub fn register(host: &Host) -> Result<(), Error> {
    let data = NodeType {
        id: DATA_FILE,
        label: "Data file",
        can_read: true,
        can_write: true,
        can_seek: true,
        ..NodeType::default()
    };
    host.register_node_type(&data)?;
    host.register_node_type(&NodeType { id: REEL_FILE, label: "Reel", can_read: true, ..NodeType::default() })?;
    host.register_profile(&Profile {
        id: "sized",
        fields: &[SIZE],
        commands: filemar_plugin_api::files::COMMANDS,
        counts: true,
        ..Profile::default()
    })
}

/// The profile of the containers of this file; `None` for the others.
pub fn profile(chain: &[&str]) -> Option<&'static str> {
    matches!(chain, ["data"] | ["tape"]).then_some("sized")
}

/// A node of the type `node_type` with the value of the profile `sized`: its size.
fn file(node_type: &str, id: &str, size: u64) -> Node {
    Node::new(node_type, id).with([files::size(size)])
}

/// The size of the node `id` of `data`.
fn data_size(id: &str) -> Option<u64> {
    match id {
        "blob.bin" => Some(BLOB),
        "small.txt" => Some(SMALL.len() as u64),
        "slow.bin" => Some(10),
        "speed.bin" => Some(SPEED),
        id => lock(&WRITTEN).get(id).map(|bytes| bytes.len() as u64),
    }
}

/// The children of the containers of this file; `None` for the others.
pub fn children(chain: &[&str]) -> Option<Vec<Node>> {
    match chain {
        ["data"] => {
            let fixed = ["blob.bin", "small.txt", "slow.bin", "speed.bin"];
            let written: Vec<String> = lock(&WRITTEN).keys().cloned().collect();
            let ids = fixed.iter().map(|id| (*id).to_owned()).chain(written);
            Some(ids.filter_map(|id| data_size(&id).map(|size| file(DATA_FILE, &id, size))).collect())
        }
        ["tape"] => Some(vec![file(REEL_FILE, "reel.bin", REEL)]),
        _ => None,
    }
}

/// The container and id of a node of this file.
fn named(chain: &[String]) -> Option<(&str, &str)> {
    match chain {
        [container, id] if matches!(container.as_str(), "data" | "tape") => Some((container, id)),
        _ => None,
    }
}

pub fn stat(host: &Host, request: &StatRequest) -> Answer<Node> {
    // A file whose type allows nothing: filemar learns that from its type.
    if request.node.chain == ["docs", "a.txt"] {
        return Answer::Now(Node::new(files::FILE, "a.txt").with([files::size(3)]));
    }
    let Some((container, id)) = named(&request.node.chain) else { return Answer::Error("No such entry".into()) };
    log(host, &format!("stat {id}"));
    let found = if container == "tape" {
        (id == "reel.bin").then(|| file(REEL_FILE, id, REEL))
    } else {
        data_size(id).map(|size| file(DATA_FILE, id, size))
    };
    found.map_or_else(|| Answer::Error("No such entry".into()), Answer::Now)
}

/// `length` bytes from `offset` of a node of `size` bytes made by `at`, and whether it ends with them.
fn slice(size: u64, offset: u64, length: u64, at: impl Fn(std::ops::Range<u64>) -> Vec<u8>) -> Bytes {
    let start = offset.min(size);
    let stop = start.saturating_add(length).min(size);
    Bytes { bytes: at(start..stop), end: stop == size }
}

pub fn read(host: &Host, request: &ReadRequest) -> Answer<Bytes> {
    let Some((level, id)) = named(&request.node.chain) else { return Answer::Error("No such entry".into()) };
    let (offset, length) = (request.offset, request.length);
    if id != "speed.bin" {
        log(host, &format!("read {id} {offset}"));
    }
    match (level, id) {
        ("tape", "reel.bin") => {
            let expected = if offset == 0 { 0 } else { REEL_AT.load(Ordering::Relaxed) };
            if offset != expected {
                return Answer::Error(format!("the reel is at {expected}, not at {offset}"));
            }
            let answer = slice(REEL, offset, length, bytes);
            REEL_AT.store(offset + answer.bytes.len() as u64, Ordering::Relaxed);
            Answer::Now(answer)
        }
        ("data", "blob.bin") => Answer::Now(slice(BLOB, offset, length, bytes)),
        ("data", "small.txt") => {
            Answer::Now(slice(SMALL.len() as u64, offset, length, |r| SMALL[r.start as usize..r.end as usize].to_vec()))
        }
        ("data", "speed.bin") => {
            static BLOCK: OnceLock<Vec<u8>> = OnceLock::new();
            let block = BLOCK.get_or_init(|| bytes(0..MIB));
            Answer::Now(slice(SPEED, offset, length, |r| {
                let mut out = Vec::with_capacity((r.end - r.start) as usize);
                let mut at = r.start;
                while at < r.end {
                    let from = (at % MIB) as usize;
                    let take = (MIB as usize - from).min((r.end - at) as usize);
                    out.extend_from_slice(&block[from..from + take]);
                    at += take as u64;
                }
                out
            }))
        }
        ("data", "slow.bin") => {
            let (host, job) = (*host, request.job);
            SLOW_JOB.store(job, Ordering::Relaxed);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(5));
                let _ = host.answer_bytes(job, &Bytes { bytes: vec![0; 10], end: true });
            });
            Answer::Later
        }
        ("data", id) => match lock(&WRITTEN).get(id) {
            Some(held) => Answer::Now(slice(held.len() as u64, offset, length, |r| {
                held[r.start as usize..r.end as usize].to_vec()
            })),
            None => Answer::Error("No such entry".into()),
        },
        _ => Answer::Error("No such entry".into()),
    }
}

pub fn write(host: &Host, request: &WriteRequest<'_>) -> Answer<()> {
    let Some(("data", id)) = named(&request.node.chain) else { return Answer::Error("This cannot be written".into()) };
    let flags = request.flags;
    if flags.discard {
        lock(&STAGED).remove(id);
        log(host, &format!("discarded {id}"));
        return Answer::Now(());
    }
    if id == "sink.bin" {
        return Answer::Now(());
    }
    let mut staged = lock(&STAGED);
    let mut written = lock(&WRITTEN);
    if !staged.contains_key(id) {
        let held = written.get(id).cloned();
        if held.is_none() && !flags.create {
            return Answer::Error("No such entry".into());
        }
        staged.insert(id.to_owned(), held.unwrap_or_default());
    }
    let Some(entry) = staged.get_mut(id) else { return Answer::Error("No such entry".into()) };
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
    Answer::Now(())
}

/// filemar cancelled a job: the slow read logs it.
pub fn cancelled(host: &Host, job: u64) {
    if job == SLOW_JOB.load(Ordering::Relaxed) {
        log(host, "cancelled read");
    }
}

/// The command `hostread`.
pub fn host_read(host: &Host) {
    let own = path(host, &["data", "blob.bin"]);
    // From the thread of the plugin's calls nobody could answer: `DEADLOCK` at once.
    let started = std::time::Instant::now();
    let in_call = host.read(&own, 0, 10);
    let mut lines = vec![format!(
        "own in a call: {}",
        if in_call.err() == Some(Error(FmStatus::DEADLOCK)) && started.elapsed() < Duration::from_secs(1) {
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
                let chunk = host.read(&path, all.len() as u64, 65_536)?;
                all.extend_from_slice(&chunk.bytes);
                if chunk.end || chunk.bytes.is_empty() {
                    return Ok(all == bytes(0..200_000));
                }
            }
        })();
        check("real file", whole);
        check("own entry", host.read(&own, 1_000_000, 5000).map(|b| b.bytes == bytes(1_000_000..1_005_000) && !b.end));
        check("own entry's end", host.read(&own, BLOB - 3, 100).map(|b| b.bytes == bytes(BLOB - 3..BLOB) && b.end));
        let reel = path(&host, &["tape", "reel.bin"]);
        check("no seek", host.read(&reel, 2_000_000, 1000).map(|b| b.bytes == bytes(2_000_000..2_001_000)));
        let status = |result: Result<Bytes, Error>, want: FmStatus| Ok(result.err() == Some(Error(want)));
        let missing = host.storage_dir().join("no-such-file");
        check("missing file", status(host.read(&missing.to_string_lossy(), 0, 10), FmStatus::NOT_FOUND));
        let plain = path(&host, &["docs", "a.txt"]);
        check("no capabilities", status(host.read(&plain, 0, 10), FmStatus::UNSUPPORTED));
        let _ = std::fs::write(host.storage_dir().join(RESULT), lines.join("\n"));
    });
}

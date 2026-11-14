//! The plugins self-test's part for 26.4 with the fixture's levels `data` (read, write, seek) and `tape` (read
//! only, no seek): the metadata of one entry; an entry read whole and from an offset; a level that cannot seek read
//! in order and refused at an offset; an entry written in chunks and read back; a writer that gives up discards its
//! entry; a fetched entry kept in filemar's cache until its plugin states another version; a read cancelled while
//! its plugin still works on it; a level without capabilities refused; a plugin's `read` for a real file, its own
//! entries, an entry that cannot seek, a missing file and a refused level; and the throughput of the socket.

use super::super::check::{StepFn, frames};
use super::plugins::State;
use super::plugins_vfs_list::{at, until, vfs};
use crate::plugins::vfs::cache;
use crate::plugins::vfs::stream::{self, Reader, StreamError, Writer};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

const MIB: u64 = 1 << 20;
/// Sizes of the fixture's entries.
const BLOB: u64 = 3 * MIB + 123;
const REEL: u64 = 5 * MIB / 2;
const SPEED: u64 = 256 * MIB;
const EVENTS: &str = "events.txt";
/// The fixture's node type of the nodes of `data`.
const DATA_FILE: &str = "data-file";
const RESULT: &str = "read-result.txt";

/// What the worker found: a check (name, passed, detail) or a note.
pub enum Line {
    Check(&'static str, bool, String),
    Note(String),
}

/// The lines of the worker once it is done.
pub type Report = Arc<Mutex<Option<Vec<Line>>>>;

/// The byte at `i` of the fixture's generated entries.
fn byte(i: u64) -> u8 {
    (i * 31 + i / 251) as u8
}

fn bytes(range: std::ops::Range<u64>) -> Vec<u8> {
    range.map(byte).collect()
}

fn read_all(path: &Path, offset: u64) -> Result<Vec<u8>, String> {
    let mut reader = Reader::open(path, offset, || false).map_err(|e| e.text())?;
    let mut all = Vec::new();
    reader.read_to_end(&mut all).map_err(|e| e.to_string())?;
    Ok(all)
}

fn write_all(path: &Path, bytes: &[u8]) -> Result<(), StreamError> {
    let mut writer = Writer::create(path, DATA_FILE, || false)?;
    for part in bytes.chunks(300_000) {
        writer.write_chunk(part)?;
    }
    writer.finish()
}

/// How often `line` stands in the fixture's log.
fn logged(storage: &Path, line: &str) -> usize {
    let events = std::fs::read_to_string(storage.join(EVENTS)).unwrap_or_default();
    events.lines().filter(|l| l.starts_with(line)).count()
}

/// Waits a moment for `line` in the fixture's log (what nobody waits for arrives late).
fn logged_soon(storage: &Path, line: &str) -> bool {
    let started = Instant::now();
    while logged(storage, line) == 0 && started.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(20));
    }
    logged(storage, line) > 0
}

/// Everything that blocks, on a worker.
fn work(storage: &Path) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut check = |name, ok: bool, detail: String| lines.push(Line::Check(name, ok, detail));
    let (blob, reel) = (at(&["data", "blob.bin"]), at(&["tape", "reel.bin"]));

    let stat = stream::stat(&blob, &|| false);
    let got = stat.as_ref().map(|s| (s.node_type(), s.is_container(), s.value(0))).map_err(StreamError::text);
    let size = filemar_plugin_host::client::Value::Number(BLOB as i64);
    check("A plugin states one node with its type and values", got == Ok((DATA_FILE, false, size)), format!("{got:?}"));
    let missing = stream::stat(&at(&["data", "nothing"]), &|| false).map(|_| ());
    let ok = missing == Err(StreamError::Failed("No such entry".into()));
    check("The plugin's error for a missing entry reaches filemar", ok, format!("{missing:?}"));

    let whole = read_all(&blob, 0);
    let ok = whole.as_ref().is_ok_and(|all| *all == bytes(0..BLOB));
    check("An entry is read whole in chunks", ok, whole.as_ref().map_or_else(Clone::clone, |a| a.len().to_string()));
    let tail = read_all(&blob, 3 * MIB);
    check("An entry is read from an offset", tail == Ok(bytes(3 * MIB..BLOB)), format!("{:?}", tail.map(|t| t.len())));

    let tape = read_all(&reel, 0);
    let ok = tape.as_ref().is_ok_and(|all| *all == bytes(0..REEL));
    check(
        "A level that cannot seek is read in order",
        ok,
        tape.as_ref().map_or_else(Clone::clone, |a| a.len().to_string()),
    );
    let refused = Reader::open(&reel, 5, || false).map(|_| ());
    let ok = refused == Err(StreamError::Unsupported { reading: true });
    check("A level that cannot seek is not read from an offset", ok, format!("{refused:?}"));
    let plain = Reader::open(&at(&["docs", "a.txt"]), 0, || false).map(|_| ());
    let ok = plain == Err(StreamError::Unsupported { reading: true });
    check("A level without capabilities is not read", ok, format!("{plain:?}"));

    let out = at(&["data", "out.bin"]);
    let content = bytes(7..7 + REEL);
    let written = write_all(&out, &content);
    let back = read_all(&out, 0);
    let ok =
        written.is_ok() && back.as_ref() == Ok(&content) && logged(storage, &format!("finished out.bin {REEL}")) == 1;
    check("An entry is written in chunks and read back", ok, format!("{written:?} {:?}", back.map(|b| b.len())));
    let gone = at(&["data", "gone.bin"]);
    let dropped = Writer::create(&gone, DATA_FILE, || false).and_then(|mut w| w.write_chunk(&bytes(0..2 * MIB)));
    let discarded = logged_soon(storage, "discarded gone.bin");
    let left = stream::stat(&gone, &|| false).map(|_| ());
    let ok = dropped.is_ok() && discarded && left.is_err();
    check("A writer that gives up discards its entry", ok, format!("{dropped:?} {discarded} {left:?}"));

    cached(storage, &mut check);
    cancelled(storage, &mut check);
    throughput(&mut lines);
    lines
}

/// filemar's copies of fetched entries.
fn cached(storage: &Path, check: &mut dyn FnMut(&'static str, bool, String)) {
    let out = at(&["data", "out.bin"]);
    let first = cache::fetch(&out, &|| false);
    let content = first.as_ref().map(|f| std::fs::read(f.file()).unwrap_or_default()).map_err(StreamError::text);
    let ok = content.as_ref().is_ok_and(|c| *c == bytes(7..7 + REEL));
    check("An entry is fetched into filemar's private folder", ok, format!("{:?}", content.map(|c| c.len())));
    let reads = logged(storage, "read out.bin");
    let again = cache::fetch(&out, &|| false);
    let same = matches!((&first, &again), (Ok(a), Ok(b)) if Arc::ptr_eq(a, b));
    let ok = same && logged(storage, "read out.bin") == reads;
    check("A fetched entry is not fetched again while its size and time stay", ok, format!("{same}"));
    let ranged =
        first.as_ref().map_err(|e| e.text()).and_then(|f| f.read(REEL - 4, 100, &|| false).map_err(|e| e.text()));
    check(
        "A range of a fetched entry is read from its copy",
        ranged == Ok((bytes(3 + REEL..7 + REEL), true)),
        String::new(),
    );
    let shorter = write_all(&out, b"new contents");
    let fresh = cache::fetch(&out, &|| false);
    let content = fresh.as_ref().map(|f| std::fs::read(f.file()).unwrap_or_default()).map_err(StreamError::text);
    let ok = shorter.is_ok() && content == Ok(b"new contents".to_vec());
    check("An entry whose size changed is fetched anew", ok, format!("{content:?}"));
    let old = first.map(|f| f.file()).unwrap_or_default();
    drop(again);
    check(
        "A copy nobody uses any more is removed",
        !old.as_os_str().is_empty() && !old.exists(),
        old.display().to_string(),
    );
}

/// A read that the caller leaves while the plugin works on it.
fn cancelled(storage: &Path, check: &mut dyn FnMut(&'static str, bool, String)) {
    let stop = Arc::new(AtomicBool::new(false));
    let (flag, started) = (stop.clone(), Instant::now());
    let reader = Reader::open(&at(&["data", "slow.bin"]), 0, move || flag.load(Ordering::Relaxed));
    let stopper = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        stop.store(true, Ordering::Relaxed);
    });
    let got = reader.and_then(|mut r| r.next_chunk());
    let _ = stopper.join();
    let ok = got == Err(StreamError::Stopped) && started.elapsed() < Duration::from_secs(3);
    let heard = logged_soon(storage, "cancelled read");
    check("A read is cancelled while its plugin works on it", ok && heard, format!("{got:?}, plugin heard: {heard}"));
}

/// The throughput of the socket: the fixture's 256 MiB read with three chunk sizes, and written.
fn throughput(lines: &mut Vec<Line>) {
    let rate = |started: Instant| SPEED as f64 / MIB as f64 / started.elapsed().as_secs_f64().max(1e-6);
    let speed = at(&["data", "speed.bin"]);
    let mut rates = Vec::new();
    for chunk in [256 << 10, 1 << 20, 4 << 20] {
        let started = Instant::now();
        let total = Reader::open(&speed, 0, || false).map(|r| r.chunk_size(chunk)).and_then(|mut reader| {
            let mut total = 0;
            while let Some(part) = reader.next_chunk()? {
                total += part.len() as u64;
            }
            Ok(total)
        });
        rates.push(format!("{} KiB chunks {:.0} MiB/s", chunk >> 10, rate(started)));
        if total != Ok(SPEED) {
            lines.push(Line::Check("256 MiB are read through the socket", false, format!("{total:?}")));
            return;
        }
    }
    lines.push(Line::Check("256 MiB are read through the socket", true, String::new()));
    let block = vec![0x5a; 1 << 20];
    let started = Instant::now();
    let written = Writer::create(&at(&["data", "sink.bin"]), DATA_FILE, || false).and_then(|mut writer| {
        for _ in 0..SPEED / MIB {
            writer.write_chunk(&block)?;
        }
        writer.finish()
    });
    lines.push(Line::Check("256 MiB are written through the socket", written.is_ok(), format!("{written:?}")));
    lines.push(Line::Note(format!(
        "stream over the socket, 256 MiB: read with {}; written with 1024 KiB chunks {:.0} MiB/s",
        rates.join(", "),
        rate(started)
    )));
}

pub fn steps(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|s, _| {
        let (report, storage): (Report, PathBuf) = (s.vfs_stream.clone(), s.vfs_storage.clone());
        crate::dialogs::spawn_worker("stream self-test", move || {
            let lines = work(&storage);
            *report.lock().unwrap_or_else(PoisonError::into_inner) = Some(lines);
        });
    }));
    v.push(until(Duration::from_secs(180), |s, _| {
        s.vfs_stream.lock().unwrap_or_else(PoisonError::into_inner).is_some()
    }));
    v.push(vfs(|s, e| {
        let lines = s.vfs_stream.lock().unwrap_or_else(PoisonError::into_inner).take();
        e.check("The stream checks ran", lines.is_some(), "");
        for line in lines.unwrap_or_default() {
            match line {
                Line::Check(name, ok, detail) => e.check(name, ok, detail),
                Line::Note(text) => e.note(text),
            }
        }
        let _ = std::fs::remove_file(s.vfs_storage.join(RESULT));
        e.root(|r, _, cx| r.run_plugin_command("plugin.vfs.hostread", None, cx));
    }));
    v.push(until(Duration::from_secs(30), |s, _| s.vfs_storage.join(RESULT).is_file()));
    v.push(frames(2));
    v.push(vfs(|s, e| {
        let got = std::fs::read_to_string(s.vfs_storage.join(RESULT)).unwrap_or_default();
        let ok = got.lines().count() == 7 && got.lines().all(|l| l.ends_with(": ok"));
        e.check("A plugin reads real files and entries of virtual file systems", ok, got.replace('\n', " | "));
    }));
}

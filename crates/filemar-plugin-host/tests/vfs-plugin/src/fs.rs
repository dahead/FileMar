//! 26.2 / 26.3: an in-memory file system, folder `mem` with the scheme `memfs` and the separator `/`, whose levels
//! filemar keeps (`cache`). Every request is logged to `events.txt` in the plugin's storage folder – `asked
//! <segments joined by |>` for entries, `described <segments>` for descriptions –, and so are a cancelled read of
//! `slow`, released levels and the message's button:
//!
//! - the top: `docs`, `slow`, `offline`, `dup`, `big`, `odd`, `flat`, `watch`, `data`, `tape` (folders),
//!   `readme.txt` (12 bytes, dated), `nosize` (no size, no times), `.hidden` (hidden); the profile `plain`: Name, Size, Date modified and
//!   the plugin's "Kind", shown as details;
//! - `docs` (titled "Documents", status "3 documents", `b.md` selected on a visit): `a.txt` (described with the
//!   address `mem:docs>a.txt`), `b.md` and `real`, a folder entry with the storage folder as real path;
//! - `slow`: described and listed later from threads: 3 entries after 300 ms, progress (3 of 5, "s3"), 2 more
//!   after another 300 ms;
//! - `offline`: the message "Not connected" with the button of the command `connect`;
//! - `dup`: names the id `x` twice; `big`: 100,000 files; `odd`: folders with the ids "", ".", ".." and "a/b",
//!   each a level titled `in "<id>"` with one file;
//! - `flat` (profile `flat`: Name, Folder, Kind; sorted by name, descending): `top.txt` in the level, `deep.txt`
//!   in the chain `docs`, and the folder `x` in the chain `odd`, `a/b`, whose level lists `found`;
//! - `watch` (profile `watch`: Name; status "v1"): `w1`, `w2`;
//! - typed addresses: `memfs://a/b` from the top, else relative to the shown level (`..` up, `.` stays).
//!
//! Commands: `touch` changes the top level through `entries_changed` (adds `new.txt`, `readme.txt` grows to 99
//! bytes, `nosize` goes); `held` writes the held levels to `held.txt`; `describe` changes the description of
//! `watch` (titled "Watched", status "v2", `w2` selected); `reprofile` registers the profile `watch` again with
//! Name and Size; `where` writes what the focused item's path names to `address.txt` (`<folder>:<segments joined by
//! |>`, or `real`).

use filemar_plugin_api::{
    Column, Command, Entry, Event, Host, Invocation, LevelInfo, Profile, ProvideReason, ProvideRequest, Provided, View,
    VirtualFolder,
};
use std::io::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

pub const FOLDER: &str = "mem";
const EVENTS: &str = "events.txt";
const HELD: &str = "held.txt";
const ADDRESS: &str = "address.txt";

/// The job of the running read of `slow` (0: none).
static SLOW_JOB: AtomicU64 = AtomicU64::new(0);

pub fn register(host: &Host) -> Result<(), filemar_plugin_api::Error> {
    host.register_column(&Column { id: "kind", title: "Kind", ..Column::default() })?;
    let commands = [
        ("connect", "Connect"),
        ("touch", "VFS touch"),
        ("held", "VFS held"),
        ("describe", "VFS describe"),
        ("reprofile", "VFS reprofile"),
        ("where", "VFS where"),
        ("hostread", "VFS host read"),
    ];
    for (id, title) in commands {
        host.register_command(&Command { id, title, ..Command::default() })?;
    }
    let plain = ["name", "size", "modified", "plugin:kind"];
    host.register_profile(&Profile { id: "plain", columns: &plain, view: Some(View::Details), ..Profile::default() })?;
    let flat = ["name", "folder", "plugin:kind"];
    host.register_profile(&Profile {
        id: "flat",
        columns: &flat,
        sort: "name",
        descending: true,
        ..Profile::default()
    })?;
    host.register_profile(&Profile { id: "watch", columns: &["name"], ..Profile::default() })?;
    host.register_virtual_folder(&VirtualFolder {
        id: FOLDER,
        title: "Memory",
        scheme: "memfs",
        separator: "/",
        cache: true,
        profile: "plain",
        ..VirtualFolder::default()
    })
}

/// Appends a line to `events.txt`.
pub fn log(host: &Host, line: &str) {
    let path = host.storage_dir().join(EVENTS);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{line}");
    }
}

pub fn invoke(host: &Host, invocation: &Invocation<'_>) -> bool {
    match invocation.command() {
        "connect" => log(host, "connected"),
        "hostread" => crate::stream::host_read(host),
        "touch" => touch(host),
        "held" => {
            let held = host.held_folders().unwrap_or_default();
            let _ = std::fs::write(host.storage_dir().join(HELD), held.join("\n"));
        }
        "describe" => describe_watch(host),
        "reprofile" => {
            let _ = host.register_profile(&Profile { id: "watch", columns: &["name", "size"], ..Profile::default() });
        }
        "where" => {
            let text = match invocation.focused().and_then(|path| host.address(path)) {
                Some(address) => format!("{}:{}", address.folder, address.segments.join("|")),
                None => "real".to_owned(),
            };
            let _ = std::fs::write(host.storage_dir().join(ADDRESS), text);
        }
        _ => return false,
    }
    true
}

pub fn event(host: &Host, event: &Event<'_>) {
    match event {
        Event::JobCancelled { job } if *job == SLOW_JOB.load(Ordering::Relaxed) => log(host, "cancelled slow"),
        Event::JobCancelled { job } => crate::stream::cancelled(host, *job),
        Event::FolderReleased { path } => log(host, &format!("released {path}")),
        _ => {}
    }
}

fn file(id: &str, size: Option<u64>, kind: &str) -> Entry {
    Entry { size, modified: size.map(|_| 1_700_000_000), cells: vec![kind.into()], ..Entry::file(id) }
}

fn folder(id: &str, label: &str) -> Entry {
    Entry { label: label.into(), cells: vec!["folder".into()], ..Entry::folder(id) }
}

fn top() -> Vec<Entry> {
    let folders = ["docs", "slow", "offline", "dup", "big", "odd", "flat", "watch", "data", "tape"];
    let mut v: Vec<Entry> = folders.iter().map(|id| folder(id, "")).collect();
    v.push(file("readme.txt", Some(12), "text"));
    v.push(Entry { cells: vec!["unknown".into()], ..Entry::file("nosize") });
    v.push(Entry { hidden: true, ..file(".hidden", Some(1), "text") });
    v
}

pub fn provide(host: &Host, request: &ProvideRequest<'_>) -> Option<Provided> {
    match request.reason {
        Some(ProvideReason::Resolve) => Some(resolve(request)),
        Some(ProvideReason::Level) => describe(host, request),
        _ => Some(entries(host, request)),
    }
}

/// The description of a chain.
fn describe(host: &Host, request: &ProvideRequest<'_>) -> Option<Provided> {
    log(host, &format!("described {}", request.segments.join("|")));
    let titled = |title: &str| LevelInfo { title: title.into(), ..LevelInfo::default() };
    Some(Provided::Level(match request.segments.as_slice() {
        ["docs"] => {
            let selected = host.entries_path(FOLDER, &["docs", "b.md"]).into_iter().collect();
            LevelInfo { status: "3 documents".into(), selected, ..titled("Documents") }
        }
        ["docs", "a.txt"] => LevelInfo { address: "mem:docs>a.txt".into(), ..LevelInfo::default() },
        ["slow"] => {
            // A description may come later too.
            let (host, job) = (*host, request.job);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(50));
                let _ = host.job_answer(job, &Provided::Level(titled("Slow")), true);
            });
            return Some(Provided::Pending);
        }
        ["odd", id] => titled(&format!("in {id:?}")),
        ["flat"] => LevelInfo { profile: "flat".into(), ..LevelInfo::default() },
        ["watch"] => LevelInfo { profile: "watch".into(), status: "v1".into(), ..LevelInfo::default() },
        // Nothing: every field at its default.
        other => LevelInfo { profile: crate::stream::profile(other)?.into(), ..LevelInfo::default() },
    }))
}

/// The entries of a level.
fn entries(host: &Host, request: &ProvideRequest<'_>) -> Provided {
    log(host, &format!("asked {}", request.segments.join("|")));
    Provided::Entries(match request.segments.as_slice() {
        [] => top(),
        ["docs"] => {
            let real = host.storage_dir().to_string_lossy().into_owned();
            vec![
                file("a.txt", Some(3), "text"),
                file("b.md", Some(5), "markdown"),
                Entry { real_path: real, ..folder("real", "") },
            ]
        }
        ["slow"] => {
            let (host, job) = (*host, request.job);
            SLOW_JOB.store(job, Ordering::Relaxed);
            std::thread::spawn(move || {
                let batch = |range: std::ops::RangeInclusive<u64>| {
                    Provided::Entries(range.map(|i| file(&format!("s{i}"), Some(i), "slow")).collect())
                };
                std::thread::sleep(Duration::from_millis(300));
                let _ = host.job_answer(job, &batch(1..=3), false);
                let _ = host.job_progress(job, Some(0.6), 3, 5, "s3");
                std::thread::sleep(Duration::from_millis(300));
                let _ = host.job_answer(job, &batch(4..=5), true);
            });
            return Provided::Pending;
        }
        ["offline"] => return Provided::Message { text: "Not connected".into(), command: "connect".into() },
        ["dup"] => vec![file("x", None, ""), file("y", None, ""), file("x", None, "")],
        ["big"] => (0..100_000).map(|i| file(&format!("item-{i:06}.dat"), Some(i), "big")).collect(),
        ["odd"] => {
            let odd = [("", "(empty)"), (".", "dot"), ("..", "dotdot"), ("a/b", "a/b")];
            odd.iter().map(|(id, label)| folder(id, label)).collect()
        }
        ["odd", _] => vec![file("inside", Some(1), "text")],
        ["flat"] => vec![
            file("top.txt", Some(1), "text"),
            Entry { chain: vec!["docs".into()], ..file("deep.txt", Some(2), "text") },
            Entry { chain: vec!["odd".into(), "a/b".into()], ..folder("x", "") },
        ],
        ["flat", "odd", "a/b", "x"] => vec![file("found", Some(1), "text")],
        ["watch"] => vec![file("w1", Some(1), "text"), file("w2", Some(2), "text")],
        other => match crate::stream::entries(other) {
            Some(entries) => entries,
            None => return Provided::Error("No such folder".into()),
        },
    })
}

/// A typed address: `memfs://a/b` from the top, else relative to the shown level.
fn resolve(request: &ProvideRequest<'_>) -> Provided {
    let (mut chain, rest): (Vec<String>, &str) = match request.text.strip_prefix("memfs://") {
        Some(rest) => (Vec::new(), rest),
        None => (request.segments.iter().map(|s| (*s).to_owned()).collect(), request.text),
    };
    for part in rest.split('/').filter(|p| !p.is_empty()) {
        match part {
            "." => {}
            ".." => {
                if chain.pop().is_none() {
                    return Provided::Error("There is nothing above the top.".into());
                }
            }
            part => chain.push(part.to_owned()),
        }
    }
    Provided::Path(chain)
}

/// Changes the top level in place.
fn touch(host: &Host) {
    let Ok(top) = host.entries_path(FOLDER, &[]) else { return };
    let added = [file("new.txt", Some(7), "text")];
    let changed = [file("readme.txt", Some(99), "text")];
    let Ok(gone) = host.entries_path(FOLDER, &["nosize"]) else { return };
    if let Err(e) = host.entries_changed(&top, &added, &changed, &[&gone]) {
        log(host, &format!("touch failed: {e}"));
    }
}

/// Describes the level `watch` anew.
fn describe_watch(host: &Host) {
    let Ok(watch) = host.entries_path(FOLDER, &["watch"]) else { return };
    let selected = host.entries_path(FOLDER, &["watch", "w2"]).into_iter().collect();
    let level = LevelInfo {
        title: "Watched".into(),
        status: "v2".into(),
        profile: "watch".into(),
        selected,
        ..LevelInfo::default()
    };
    if let Err(e) = host.level_changed(&watch, &level) {
        log(host, &format!("describe failed: {e}"));
    }
}

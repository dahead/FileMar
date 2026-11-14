//! 26.2: an in-memory file system, folder `mem` with the scheme `memfs` and the separator `/`, whose levels filemar
//! keeps (`cache`). Every level the plugin is asked for is logged to `events.txt` in its storage folder (`asked
//! <segments joined by |>`), and so are cancelled reads, released levels and the message's button:
//!
//! - the top: `docs`, `slow`, `offline`, `dup`, `big`, `odd` (folders), `readme.txt` (12 bytes, dated),
//!   `nosize` (no size, no times), `.hidden` (hidden); columns Name, Size, Date modified and the plugin's "Kind";
//! - `docs` (titled "Documents"): `a.txt`, `b.md` and `real`, a folder entry with the storage folder as real path;
//! - `slow`: answers later from a thread, 3 entries after 300 ms, 2 more after another 300 ms;
//! - `offline`: the message "Not connected" with the button of the command `connect`;
//! - `dup`: names the id `x` twice; `big`: 100,000 files; `odd`: folders with the ids "", ".", ".." and "a/b",
//!   each a level titled `in "<id>"` with one file;
//! - typed addresses: `memfs://a/b` from the top, else relative to the shown level (`..` up, `.` stays).
//!
//! The command `touch` changes the top level through `entries_changed` (adds `new.txt`, `readme.txt` grows to 99
//! bytes, `nosize` goes); `held` writes the held levels to `held.txt`.

use filemar_plugin_api::{
    Column, Command, Entries, Entry, Event, Host, ProvideReason, ProvideRequest, Provided, View,
    VirtualFolder,
};
use std::io::Write as _;
use std::time::Duration;

pub const FOLDER: &str = "mem";
const EVENTS: &str = "events.txt";
const HELD: &str = "held.txt";

pub fn register(host: &Host) -> Result<(), filemar_plugin_api::Error> {
    host.register_column(&Column { id: "kind", title: "Kind", ..Column::default() })?;
    for (id, title) in [("connect", "Connect"), ("touch", "VFS touch"), ("held", "VFS held")] {
        host.register_command(&Command { id, title, ..Command::default() })?;
    }
    host.register_virtual_folder(&VirtualFolder {
        id: FOLDER,
        title: "Memory",
        scheme: "memfs",
        separator: "/",
        cache: true,
        view: Some(View::Details),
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

pub fn invoke(host: &Host, command: &str) -> bool {
    match command {
        "connect" => log(host, "connected"),
        "touch" => touch(host),
        "held" => {
            let held = host.held_folders().unwrap_or_default();
            let _ = std::fs::write(host.storage_dir().join(HELD), held.join("\n"));
        }
        _ => return false,
    }
    true
}

pub fn event(host: &Host, event: &Event<'_>) {
    match event {
        Event::FolderCancelled { job, path } => log(host, &format!("cancelled {job} {path}")),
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
    let mut v: Vec<Entry> = ["docs", "slow", "offline", "dup", "big", "odd"].iter().map(|id| folder(id, "")).collect();
    v.push(file("readme.txt", Some(12), "text"));
    v.push(Entry { cells: vec!["unknown".into()], ..Entry::file("nosize") });
    v.push(Entry { hidden: true, ..file(".hidden", Some(1), "text") });
    v
}

fn listed(entries: Vec<Entry>, title: &str) -> Provided {
    let columns = ["name", "size", "modified", "plugin:kind"].map(String::from).to_vec();
    Provided::Entries(Entries { entries, title: title.into(), columns, ..Entries::default() })
}

pub fn provide(host: &Host, request: &ProvideRequest<'_>) -> Option<Provided> {
    if request.reason == Some(ProvideReason::Resolve) {
        return Some(resolve(request));
    }
    log(host, &format!("asked {}", request.segments.join("|")));
    Some(match request.segments.as_slice() {
        [] => listed(top(), ""),
        ["docs"] => {
            let real = host.storage_dir().to_string_lossy().into_owned();
            let entries = vec![
                file("a.txt", Some(3), "text"),
                file("b.md", Some(5), "markdown"),
                Entry { real_path: real, ..folder("real", "") },
            ];
            listed(entries, "Documents")
        }
        ["slow"] => {
            let (host, job) = (*host, request.job);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(300));
                let first = (1..=3).map(|i| file(&format!("s{i}"), Some(i), "slow")).collect();
                let _ = host.set_entries(job, &listed(first, "Slow"), false);
                std::thread::sleep(Duration::from_millis(300));
                let rest = (4..=5).map(|i| file(&format!("s{i}"), Some(i), "slow")).collect();
                let _ = host.set_entries(job, &listed(rest, "Slow"), true);
            });
            Provided::Pending
        }
        ["offline"] => Provided::Message { text: "Not connected".into(), command: "connect".into() },
        ["dup"] => listed(vec![file("x", None, ""), file("y", None, ""), file("x", None, "")], ""),
        ["big"] => listed((0..100_000).map(|i| file(&format!("item-{i:06}.dat"), Some(i), "big")).collect(), ""),
        ["odd"] => {
            let odd = [("", "(empty)"), (".", "dot"), ("..", "dotdot"), ("a/b", "a/b")];
            listed(odd.iter().map(|(id, label)| folder(id, label)).collect(), "")
        }
        ["odd", id] => listed(vec![file("inside", Some(1), "text")], &format!("in {id:?}")),
        _ => Provided::Error("No such folder".into()),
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
    if let Err(e) = host.entries_changed(&top, &added, &changed, &["nosize"]) {
        log(host, &format!("touch failed: {e}"));
    }
}

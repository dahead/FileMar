//! The plugins self-test's part for 26.10 with the fixture's root `memxfer://` and its folder `open`: Enter on a
//! file node hands a local copy – named by its label, dated by its time – to the program (recorded here instead of
//! started); opened again, the same copy; saved in the program, the copy is written back; saved while the node
//! changed in its plugin, a question comes first; a node that cannot be written opens read-only; Open with is
//! offered for files only; a node of the plugin's own type is not opened; and a drag fetches nodes for other
//! programs as files and folders.

use super::super::check::{StepFn, frames};
use super::plugins::State;
use super::plugins_vfs_list::{events, go, until, vfs};
use crate::commands::Cmd;
use crate::plugins::vfs::opened::{self, Program};
use filemar_core::chain;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// The local copies handed to "programs", in order.
static LAUNCHED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn record(local: &Path, _: Program) {
    LAUNCHED.lock().unwrap_or_else(PoisonError::into_inner).push(local.to_path_buf());
}

fn launched() -> Vec<PathBuf> {
    LAUNCHED.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

fn at(ids: &[&str]) -> PathBuf {
    PathBuf::from(chain::path("vfs", "xfer", ids))
}

fn logged(s: &State, line: &str) -> bool {
    events(s).lines().any(|l| l == line || l.starts_with(&format!("{line} ")))
}

fn mtime(path: &Path) -> i64 {
    let modified = std::fs::metadata(path).and_then(|m| m.modified());
    modified.map(filemar_core::dir_reader::unix_secs).unwrap_or(0)
}

/// What the node `path` holds now, read through its stream.
fn held(path: &Path) -> String {
    crate::plugins::vfs::contents::text(path, 1 << 16, &|| false).ok().flatten().map(|(t, _)| t).unwrap_or_default()
}

fn open_first(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|_, e| {
        opened::launch_instead(Some(record));
        LAUNCHED.lock().unwrap_or_else(PoisonError::into_inner).clear();
        e.select(&["note.txt"]);
        let with = e.read(|r, cx| r.command_enabled(Cmd::OpenWith, cx));
        e.check("Open with is offered for a node that is a file", with, "");
        e.run(Cmd::Open);
    }));
    v.push(until(Duration::from_secs(10), |_, _| !launched().is_empty()));
    v.push(vfs(|_, e| {
        let local = launched().first().cloned().unwrap_or_default();
        let text = std::fs::read_to_string(&local).unwrap_or_default();
        let named = local.file_name().is_some_and(|n| n == "note.txt");
        let ok = named && text == "note\n" && mtime(&local) == 1_600_000_000;
        e.check(
            "Enter opens a file node's local copy, named and dated like the node",
            ok,
            format!("{local:?} {text:?}"),
        );
        e.run(Cmd::Open);
    }));
    v.push(until(Duration::from_secs(10), |_, _| launched().len() == 2));
    v.push(vfs(|_, e| {
        let all = launched();
        e.check("Opened again, the node's copy is the same", all.first() == all.get(1), format!("{all:?}"));
    }));
}

fn write_back(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|_, e| {
        let local = launched().first().cloned().unwrap_or_default();
        let saved = std::fs::write(&local, "note, edited\n");
        e.check("The program saves the copy", saved.is_ok(), format!("{saved:?}"));
    }));
    let written = |s: &State| logged(s, "xfer finished open/note.txt 13");
    v.push(until(Duration::from_secs(20), move |s, _| written(s)));
    v.push(vfs(move |s, e| {
        let now = held(&at(&["open", "note.txt"]));
        let ok = written(s) && now == "note, edited\n";
        e.check("A saved copy is written back to its node", ok, now);
        // Changed in its plugin: the next save asks first.
        let theirs = crate::plugins::vfs::contents::write_text(&at(&["open", "note.txt"]), "xfer-file", "theirs\n");
        e.check("The node changes in its plugin", theirs.is_ok(), format!("{theirs:?}"));
    }));
    v.push(vfs(|_, e| {
        let local = launched().first().cloned().unwrap_or_default();
        let saved = std::fs::write(&local, "mine again\n");
        e.check("The program saves the copy once more", saved.is_ok(), format!("{saved:?}"));
    }));
    v.push(until(Duration::from_secs(20), |_, e| e.read(|r, _| r.bench_confirm_open())));
    v.push(vfs(|_, e| {
        let now = held(&at(&["open", "note.txt"]));
        let asked = e.read(|r, _| r.bench_confirm_open());
        e.check(
            "A copy saved after its node changed asks before it replaces the node",
            asked && now == "theirs\n",
            now,
        );
        e.key("enter");
    }));
    let replaced = || held(&at(&["open", "note.txt"])) == "mine again\n";
    v.push(until(Duration::from_secs(20), move |_, _| replaced()));
    v.push(vfs(move |_, e| {
        e.check("Replace writes the copy to the node", replaced(), held(&at(&["open", "note.txt"])))
    }));
}

fn others(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|_, e| {
        e.select(&["ro.txt"]);
        e.run(Cmd::Open);
    }));
    v.push(until(Duration::from_secs(10), |_, _| launched().len() == 3));
    v.push(vfs(|_, e| {
        let local = launched().last().cloned().unwrap_or_default();
        let read_only = std::fs::metadata(&local).is_ok_and(|m| m.permissions().readonly());
        e.check("A node that cannot be written opens read-only", read_only, format!("{local:?}"));
    }));
    go(v, at(&[]));
    v.push(vfs(|_, e| {
        e.select(&["open"]);
        let with = e.read(|r, cx| r.command_enabled(Cmd::OpenWith, cx));
        e.check("Open with is not offered for a folder node", !with, "");
    }));
}

/// A node of the fixture's own type (a row of `memdb://`) is not opened in a program.
fn own_type(v: &mut Vec<StepFn<State>>) {
    go(v, PathBuf::from(chain::path("vfs", "db", &["users"])));
    v.push(vfs(|_, e| {
        e.select(&["r1"]);
        e.run(Cmd::Open);
    }));
    v.push(frames(3));
    v.push(vfs(|_, e| {
        // The list's message (the window's last one may still be shown above it).
        let message = e.read(|r, cx| r.active_list().and_then(|l| l.read(cx).bench_messages().0)).unwrap_or_default();
        let ok = launched().len() == 3 && message == "Its plugin does not open this item.";
        e.check("A node of the plugin's own type is not opened in a program", ok, message);
    }));
}

/// A drag of a file node and a folder node fetches them as a file and a folder.
fn drag_out(v: &mut Vec<StepFn<State>>) {
    let cell = std::rc::Rc::new(std::cell::RefCell::new(None));
    let started = cell.clone();
    v.push(vfs(move |_, _| {
        let nodes = vec![at(&["docs", "a.txt"]), at(&["open"])];
        *started.borrow_mut() = Some(crate::plugins::vfs::drag_out::fetch(nodes));
    }));
    let ready = cell.clone();
    let done = move || ready.borrow().as_ref().is_some_and(|(p, _): &(crate::drop::Prepared, _)| p.get().is_some());
    v.push(until(Duration::from_secs(20), move |_, _| done()));
    v.push(vfs(move |_, e| {
        let got = cell.borrow_mut().take().and_then(|(p, _)| p.get().cloned());
        let paths = got.clone().and_then(Result::ok).unwrap_or_default();
        let name = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let names: Vec<String> = paths.iter().map(name).collect();
        let file = paths.first().and_then(|p| std::fs::read_to_string(p).ok());
        let folder = paths.get(1).is_some_and(|p| p.join("note.txt").is_file() && p.join("ro.txt").is_file());
        let ok = names == ["a.txt", "open"] && file.as_deref() == Some("alpha\n") && folder;
        e.check("A drag fetches nodes for other programs as files and folders", ok, format!("{got:?}"));
        opened::launch_instead(None);
    }));
}

pub fn steps(v: &mut Vec<StepFn<State>>) {
    go(v, at(&["open"]));
    open_first(v);
    write_back(v);
    others(v);
    own_type(v);
    drag_out(v);
}

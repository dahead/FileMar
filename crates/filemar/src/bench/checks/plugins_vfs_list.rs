//! The plugins self-test's part for 26.2 with the fixture's in-memory file system (`memfs://`, folder `mem` of plugin
//! `vfs`): the top level with the plugin's columns and an empty cell for a missing size; entering a folder entry,
//! Up selecting where it came from, Back showing a kept level without asking the plugin; a level answered later in
//! batches (the first shown at once), its read cancelled by leaving; a message with its button; an id named twice
//! refused; segments no path could hold; typed addresses with the scheme and relative ones; Copy path as the
//! address, Copy off for entries; entries changed in place keeping the selection; the held levels; a released
//! level; 100,000 entries with the time they took. With 26.3 the level's title, status text and preselection come
//! from its description, also a late one.

use super::super::check::{Env, StepFn, act, frames, wait_until};
use super::plugins::State;
use crate::commands::Cmd;
use crate::list::BenchLevel;
use filemar_core::chain;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const EVENTS: &str = "events.txt";

pub(super) fn at(segments: &[&str]) -> PathBuf {
    PathBuf::from(chain::path("vfs", "mem", segments))
}

pub(super) fn level(e: &Env) -> BenchLevel {
    e.read(|r, cx| r.active_list().map(|l| l.read(cx).bench_level()).unwrap_or_default())
}

pub(super) fn names(e: &Env) -> Vec<String> {
    e.list_names().0
}

pub(super) fn events(s: &State) -> String {
    std::fs::read_to_string(s.vfs_storage.join(EVENTS)).unwrap_or_default()
}

/// How often the plugin was asked for the level `segments`.
fn asked(s: &State, segments: &[&str]) -> usize {
    let line = format!("asked {}", segments.join("|"));
    events(s).lines().filter(|l| *l == line).count()
}

pub(super) fn vfs(mut f: impl FnMut(&mut State, &mut Env) + 'static) -> StepFn<State> {
    act(move |s: &mut State, e: &mut Env| {
        if !s.vfs_off {
            f(s, e);
        }
    })
}

pub(super) fn until(limit: Duration, mut done: impl FnMut(&mut State, &mut Env) -> bool + 'static) -> StepFn<State> {
    wait_until(limit, move |s: &mut State, e: &mut Env| s.vfs_off || done(s, e))
}

/// Shows `path` in the active tab and waits until it is read.
pub(super) fn go(v: &mut Vec<StepFn<State>>, path: PathBuf) {
    let wanted = path.clone();
    v.push(vfs(move |_, e| {
        let path = path.clone();
        e.root(|r, _, cx| r.go(path, cx));
    }));
    v.push(until(Duration::from_secs(10), move |_, e| e.active_path() == wanted && e.list_loaded()));
    v.push(frames(2));
}

pub fn steps(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|s, _| {
        let _ = std::fs::remove_file(s.vfs_storage.join(EVENTS));
    }));
    top_level(v);
    levels(v);
    late_batches(v);
    messages(v);
    addresses(v);
    changes(v);
    super::plugins_vfs_base::steps(v);
    super::plugins_vfs_nodes::steps(v);
    big(v);
}

fn top_level(v: &mut Vec<StepFn<State>>) {
    go(v, at(&[]));
    v.push(vfs(|_, e| {
        let (names, level) = (names(e), level(e));
        let ok = names.iter().any(|n| n == "docs") && names.iter().any(|n| n == "readme.txt");
        e.check("A virtual file system lists its entries", ok, names.join(", "));
        let ok = level.columns == ["name", "plugin.vfs.size", "plugin.vfs.modified", "plugin.vfs.kind"];
        e.check("The fields of a profile are the columns of its level", ok, level.columns.join(", "));
        let cells = |name: &str| level.node(name).map(|n| n.cells.clone()).unwrap_or_default();
        let (readme, nosize) = (cells("readme.txt"), cells("nosize"));
        let ok =
            readme.first().is_some_and(|size| size == "1 KB") && readme.get(1).is_some_and(|date| !date.is_empty());
        e.check(
            "A size and a time are shown like a file's",
            ok && readme.get(2).is_some_and(|k| k == "text"),
            readme.join(" | "),
        );
        let ok = nosize.len() == 3 && nosize[0].is_empty() && nosize[1].is_empty() && nosize[2] == "unknown";
        e.check("A node without a value has an empty cell", ok, nosize.join(" | "));
        e.select(&["docs"]);
        e.run(Cmd::Open);
    }));
    v.push(until(Duration::from_secs(10), |_, e| e.active_path() == at(&["docs"]) && e.list_loaded()));
    v.push(frames(2));
    v.push(vfs(|_, e| {
        let names = names(e);
        let ok = e.active_path() == at(&["docs"]) && names.iter().any(|n| n == "a.txt");
        e.check("Entering a folder entry shows its level", ok, names.join(", "));
        let title = crate::plugins::virtual_folders::name(&at(&["docs"])).unwrap_or_default();
        e.check("A level is named by the title of its description", title == "Documents", title);
        let (status, selected) = (level(e).status, e.list_names().2);
        let ok = status == "3 documents" && selected == ["b.md"];
        e.check(
            "A description gives the status text and selects entries by address",
            ok,
            format!("{status} {selected:?}"),
        );
        let address = crate::plugins::vfs::address::display(&at(&["docs"])).unwrap_or_default();
        e.check("The address bar shows the scheme and the segments", address == "memfs://docs", address);
        e.run(Cmd::ParentFolder);
    }));
    v.push(until(Duration::from_secs(10), |_, e| e.active_path() == at(&[]) && e.list_loaded()));
    v.push(frames(2));
    v.push(vfs(|_, e| {
        let cursor = e.list_names().1.unwrap_or_default();
        e.check("Up shows the level above with the one we came from selected", cursor == "docs", cursor);
        e.run(Cmd::Back);
    }));
    v.push(until(Duration::from_secs(10), |_, e| e.active_path() == at(&["docs"]) && e.list_loaded()));
    v.push(vfs(|s, e| {
        let n = asked(s, &["docs"]);
        e.check("A kept level shows again without asking its plugin", n == 1, format!("asked {n} times"));
    }));
}

fn levels(v: &mut Vec<StepFn<State>>) {
    go(v, at(&["odd"]));
    v.push(vfs(|_, e| {
        let names = names(e);
        e.check("Entries may have any id", names.len() == 4, names.join(", "));
        e.select(&["dotdot"]);
        e.run(Cmd::Open);
    }));
    v.push(until(Duration::from_secs(10), |_, e| e.active_path() == at(&["odd", ".."]) && e.list_loaded()));
    v.push(frames(2));
    v.push(vfs(|_, e| {
        let title = crate::plugins::virtual_folders::name(&e.active_path()).unwrap_or_default();
        let ok = e.active_path() == at(&["odd", ".."]) && title == "in \"..\"";
        e.check("The segment \"..\" reaches the plugin unchanged", ok, title);
    }));
    go(v, at(&["dup"]));
    v.push(vfs(|_, e| {
        let error = e.list_messages().1.unwrap_or_default();
        e.check("An answer naming an id twice is refused", error.contains("twice"), error);
    }));
}

fn late_batches(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|_, e| {
        e.root(|r, _, cx| r.go(at(&["slow"]), cx));
    }));
    v.push(until(Duration::from_secs(5), |_, e| !names(e).is_empty()));
    v.push(vfs(|_, e| {
        let (n, loading) = (names(e).len(), !e.list_loaded());
        e.check(
            "The first batch of a later answer shows at once",
            n == 3 && loading,
            format!("{n}, loading {loading}"),
        );
    }));
    v.push(until(Duration::from_secs(5), |_, e| e.list_loaded()));
    v.push(vfs(|_, e| {
        let n = names(e).len();
        e.check("The last batch completes the level", n == 5, n.to_string());
        let title = crate::plugins::virtual_folders::name(&at(&["slow"])).unwrap_or_default();
        e.check("A description that comes later names the level", title == "Slow", title);
        e.run(Cmd::Refresh);
        e.root(|r, _, cx| r.go(at(&[]), cx));
    }));
    v.push(until(Duration::from_secs(5), |s, _| events(s).contains("cancelled")));
    v.push(vfs(|s, e| {
        let ok = events(s).lines().any(|l| l == "cancelled slow");
        e.check("Leaving a level that is read cancels its job", ok, "");
    }));
}

fn messages(v: &mut Vec<StepFn<State>>) {
    go(v, at(&["offline"]));
    v.push(vfs(|_, e| {
        let level = level(e);
        let ok = level.message.as_deref() == Some("Not connected") && level.button.as_deref() == Some("Connect");
        e.check("A plugin's message shows with its button", ok, format!("{:?} {:?}", level.message, level.button));
        e.root(|r, _, cx| {
            r.active_list().map(|l| l.update(cx, |l, cx| l.bench_press_message_button(cx)));
        });
    }));
    v.push(until(Duration::from_secs(5), |s, _| events(s).contains("connected")));
    v.push(vfs(|s, e| e.check("The message's button runs its command", events(s).contains("connected"), "")));
}

fn addresses(v: &mut Vec<StepFn<State>>) {
    go(v, at(&[]));
    v.push(vfs(|_, e| {
        e.root(|r, window, cx| r.begin_address_edit(window, cx));
        e.key("ctrl-a");
        e.type_text("memfs://docs");
        e.key("enter");
    }));
    v.push(until(Duration::from_secs(10), |_, e| e.active_path() == at(&["docs"]) && e.list_loaded()));
    v.push(vfs(|_, e| {
        e.check("An address with the scheme goes to its plugin", e.active_path() == at(&["docs"]), "");
        e.root(|r, window, cx| r.begin_address_edit(window, cx));
        e.key("ctrl-a");
        e.type_text("..");
        e.key("enter");
    }));
    v.push(until(Duration::from_secs(10), |_, e| e.active_path() == at(&[]) && e.list_loaded()));
    v.push(frames(2));
    v.push(vfs(|_, e| {
        e.check("Relative input goes to the shown level's plugin", e.active_path() == at(&[]), "");
        e.select(&["readme.txt"]);
        // What Copy path asks on a worker; the self-test may wait for it here.
        let copied = crate::plugins::vfs::address::entry_text(&at(&["readme.txt"])).unwrap_or_default();
        e.check("Copy path of an entry is its address", copied == "memfs://readme.txt", copied);
        let (copy, open) = e.read(|r, cx| (r.command_enabled(Cmd::Copy, cx), r.command_enabled(Cmd::Open, cx)));
        e.check("Copy is off for entries without a real path, Open stays", !copy && open, format!("{copy} {open}"));
    }));
}

fn changes(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|_, e| {
        e.select(&["docs"]);
        e.root(|r, _, cx| r.run_plugin_command("plugin.vfs.touch", None, cx));
    }));
    v.push(until(Duration::from_secs(5), |_, e| names(e).iter().any(|n| n == "new.txt")));
    v.push(vfs(|_, e| {
        let level = level(e);
        let (names, _, selected) = e.list_names();
        let readme = level.node("readme.txt").and_then(|n| n.values.first().cloned());
        let ok = readme.as_deref() == Some("99") && !names.iter().any(|n| n == "nosize") && selected == ["docs"];
        e.check("Entries change in place and the selection stays", ok, format!("{readme:?} {selected:?}"));
        e.root(|r, _, cx| r.run_plugin_command("plugin.vfs.held", None, cx));
    }));
    v.push(until(Duration::from_secs(5), |s, _| s.vfs_storage.join("held.txt").is_file()));
    v.push(vfs(|s, e| {
        let held = std::fs::read_to_string(s.vfs_storage.join("held.txt")).unwrap_or_default();
        let top = at(&[]).to_string_lossy().into_owned();
        e.check("The plugin learns the levels filemar holds", held.lines().any(|l| l == top), held);
        e.open_tab(at(&["odd", "a/b"]));
    }));
    v.push(until(Duration::from_secs(10), |_, e| e.active_path() == at(&["odd", "a/b"]) && e.list_loaded()));
    v.push(vfs(|_, e| {
        let id = e.tabs(|t| t.active_tab().id);
        e.tab_cmd(crate::tabs::menu::TabCmd::Close(id));
    }));
    let released = format!("released {}", at(&["odd", "a/b"]).to_string_lossy());
    let wanted = released.clone();
    v.push(until(Duration::from_secs(5), move |s, _| events(s).lines().any(|l| l == wanted)));
    v.push(vfs(move |s, e| {
        let ok = events(s).lines().any(|l| l == released);
        e.check("A level no list holds any more is released", ok, "");
    }));
}

fn big(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|s, e| {
        s.started = Some(Instant::now());
        e.root(|r, _, cx| r.go(at(&["big"]), cx));
    }));
    v.push(until(Duration::from_secs(30), |_, e| e.list_loaded() && names(e).len() == 100_000));
    v.push(vfs(|s, e| {
        let n = names(e).len();
        let ms = s.started.take().map_or(0, |t| t.elapsed().as_millis());
        e.check("A level of 100,000 entries is listed", n == 100_000, n.to_string());
        e.note(format!("100,000 entries of a virtual file system listed in {ms} ms"));
    }));
    v.push(vfs(|s, e| {
        let root = s.root.clone();
        e.root(|r, _, cx| r.go(root, cx));
    }));
    v.push(until(Duration::from_secs(10), |_, e| e.list_loaded()));
}

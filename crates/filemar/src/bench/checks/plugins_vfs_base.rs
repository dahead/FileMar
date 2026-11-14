//! The plugins self-test's part for 26.3 with the fixture's in-memory file system: a level is described once per
//! visit and not on a refresh; an entry's address text comes from its plugin; the plugin reads what a path names;
//! a level with a profile of its own (columns, sort) and entries that lie deeper (the Folder column, entering one);
//! a description and a profile changed in place; the progress of a job.

use super::super::check::{StepFn, frames};
use super::plugins::State;
use super::plugins_vfs_list::{at, events, go, level, names, until, vfs};
use crate::commands::Cmd;
use std::time::Duration;

const ADDRESS: &str = "address.txt";

/// How often the plugin was asked to describe the chain `segments`.
fn described(s: &State, segments: &[&str]) -> usize {
    let line = format!("described {}", segments.join("|"));
    events(s).lines().filter(|l| *l == line).count()
}

/// Runs the fixture's command `where` on the selection and waits for its answer.
fn ask_where(v: &mut Vec<StepFn<State>>, select: &'static str) {
    v.push(vfs(move |s, e| {
        let _ = std::fs::remove_file(s.vfs_storage.join(ADDRESS));
        e.select(&[select]);
        e.root(|r, _, cx| r.run_plugin_command("plugin.vfs.where", None, cx));
    }));
    v.push(until(Duration::from_secs(5), |s, _| s.vfs_storage.join(ADDRESS).is_file()));
}

fn answer(s: &State) -> String {
    std::fs::read_to_string(s.vfs_storage.join(ADDRESS)).unwrap_or_default()
}

pub fn steps(v: &mut Vec<StepFn<State>>) {
    descriptions(v);
    profiles(v);
    changed(v);
    progress(v);
}

fn descriptions(v: &mut Vec<StepFn<State>>) {
    go(v, at(&["docs"]));
    v.push(vfs(|_, e| e.run(Cmd::Refresh)));
    v.push(frames(2));
    v.push(until(Duration::from_secs(10), |_, e| e.list_loaded()));
    v.push(vfs(|s, e| {
        let n = described(s, &["docs"]);
        e.check("A level is described once per visit, not on a refresh", n == 1, format!("described {n} times"));
        let copied = crate::plugins::vfs::address::entry_text(&at(&["docs", "a.txt"])).unwrap_or_default();
        e.check("The plugin says the address text of an entry", copied == "mem:docs>a.txt", copied);
    }));
    ask_where(v, "a.txt");
    v.push(vfs(|s, e| {
        let named = answer(s);
        e.check("The plugin reads what an entry's address names", named == "mem:docs|a.txt", named);
    }));
    ask_where(v, "real");
    v.push(vfs(|s, e| {
        let named = answer(s);
        e.check("An entry with a real path is named by that path", named == "real", named);
    }));
}

fn profiles(v: &mut Vec<StepFn<State>>) {
    go(v, at(&["flat"]));
    v.push(vfs(|_, e| {
        let (names, level) = (names(e), level(e));
        let ok = level.columns == ["name", "folder", "plugin.vfs.kind"];
        e.check("A level shows the columns of the profile it names", ok, level.columns.join(", "));
        let ok = names == ["x", "top.txt", "deep.txt"];
        e.check("A profile sorts the first show of its level", ok, names.join(", "));
        let folder = |name: &str| level.folders.iter().find(|(n, _)| n == name).map(|(_, f)| f.clone());
        let got = (folder("top.txt"), folder("deep.txt"), folder("x"));
        let ok = got == (Some(String::new()), Some("docs".into()), Some("odd/a/b".into()));
        e.check("The Folder column shows the chain of an entry that lies deeper", ok, format!("{got:?}"));
        e.select(&["x"]);
        e.run(Cmd::Open);
    }));
    let deep = || at(&["flat", "odd", "a/b", "x"]);
    v.push(until(Duration::from_secs(10), move |_, e| e.active_path() == deep() && e.list_loaded()));
    v.push(frames(2));
    v.push(vfs(move |_, e| {
        let (names, level) = (names(e), level(e));
        let ok = e.active_path() == deep() && names == ["found"];
        e.check("The address of a deeper entry is its level, its chain and its id", ok, names.join(", "));
        let ok = level.columns == ["name", "plugin.vfs.size", "plugin.vfs.modified", "plugin.vfs.kind"];
        e.check("A level that names no profile uses its root's", ok, level.columns.join(", "));
    }));
}

fn changed(v: &mut Vec<StepFn<State>>) {
    go(v, at(&["watch"]));
    v.push(vfs(|_, e| {
        let level = level(e);
        let ok = level.status == "v1" && level.columns == ["name"];
        e.check("A level shows its description's status text", ok, format!("{} {:?}", level.status, level.columns));
        e.root(|r, _, cx| r.run_plugin_command("plugin.vfs.describe", None, cx));
    }));
    v.push(until(Duration::from_secs(5), |_, e| level(e).status == "v2"));
    v.push(frames(2));
    v.push(vfs(|_, e| {
        let title = crate::plugins::virtual_folders::name(&at(&["watch"])).unwrap_or_default();
        let (status, selected) = (level(e).status, e.list_names().2);
        let ok = status == "v2" && title == "Watched" && selected == ["w2"];
        e.check("A description changed in place reaches the shown level", ok, format!("{status} {title} {selected:?}"));
        e.root(|r, _, cx| r.run_plugin_command("plugin.vfs.reprofile", None, cx));
    }));
    v.push(until(Duration::from_secs(5), |_, e| level(e).columns.len() == 2));
    v.push(vfs(|_, e| {
        let columns = level(e).columns;
        e.check(
            "A profile registered again replaces the shown columns",
            columns == ["name", "plugin.vfs.size"],
            columns.join(", "),
        );
    }));
}

fn progress(v: &mut Vec<StepFn<State>>) {
    go(v, at(&["slow"]));
    v.push(vfs(|_, e| e.run(Cmd::Refresh)));
    v.push(until(Duration::from_secs(5), |_, e| level(e).progress.is_some() || e.list_loaded()));
    v.push(vfs(|_, e| {
        let progress = level(e).progress;
        let ok = progress.as_ref().is_some_and(|(percent, item)| *percent == 60 && item == "s3");
        e.check("A job reports its progress while it is pending", ok, format!("{progress:?}"));
    }));
    v.push(until(Duration::from_secs(5), |_, e| e.list_loaded()));
    v.push(vfs(|_, e| {
        let (n, progress) = (names(e).len(), level(e).progress);
        e.check("A job's progress ends with the job", n == 5 && progress.is_none(), format!("{n} {progress:?}"));
    }));
}

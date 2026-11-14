//! The plugins self-test's part for 26.8 with the fixture's root `memops://`: the capabilities of the node types
//! turn filemar's commands on and off; Enter activates a tool through its plugin, and so does its typed address;
//! a plugin's `open` of that node; the inline rename and "New" with the container's node types, a name the plugin refuses; copy, cut and paste
//! inside the root; the plugin's search of a container; a delete into the plugin's trash that reports progress and
//! is paused and resumed on its card; a final delete after the confirmation.

use super::super::check::{Env, StepFn, frames};
use super::plugins::State;
use super::plugins_vfs_list::{events, go, names, until, vfs};
use crate::commands::Cmd;
use crate::list::Scope;
use filemar_core::chain;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The fixture's command that opens the tool `run` with the host's `open`.
const OPEN: &str = "plugin.vfs.opsopen";

fn at(segments: &[&str]) -> PathBuf {
    PathBuf::from(chain::path("vfs", "ops", segments))
}

fn enabled(e: &Env, cmd: Cmd) -> bool {
    e.read(|r, cx| r.command_enabled(cmd, cx))
}

/// What the fixture logged about the operations of this part.
fn ops_log(s: &State) -> String {
    const WORDS: [&str; 9] =
        ["activated", "renamed", "created", "copied", "moved", "paused", "resumed", "trashed", "deleted"];
    let lines = events(s);
    let ops = lines.lines().filter(|l| WORDS.iter().any(|w| l.starts_with(w)));
    ops.collect::<Vec<_>>().join(" | ")
}

fn logged(s: &State, line: &str) -> bool {
    events(s).lines().any(|l| l == line)
}

fn sorted(e: &Env) -> Vec<String> {
    let mut shown = names(e);
    shown.sort();
    shown
}

fn has(e: &Env, name: &str) -> bool {
    names(e).iter().any(|n| n == name)
}

/// Types `name` into the open inline name field and confirms it.
fn type_name(v: &mut Vec<StepFn<State>>, name: &'static str) {
    v.push(frames(3));
    v.push(vfs(move |_, e| {
        e.type_text(name);
        e.press("enter");
    }));
}

fn the_list(e: &mut Env, f: impl FnOnce(&mut crate::list::FileList, &mut gpui::Context<crate::list::FileList>)) {
    e.root(|r, _, cx| {
        if let Some(list) = r.active_list() {
            list.update(cx, f);
        }
    });
}

fn rename_target(e: &Env) -> Option<String> {
    e.read(|r, cx| r.active_list().and_then(|l| l.read(cx).bench_rename_target().map(str::to_owned)))
}

fn gates(v: &mut Vec<StepFn<State>>) {
    go(v, at(&[]));
    v.push(vfs(|_, e| {
        let shown = sorted(e);
        e.check(
            "A root of nodes the user changes is listed",
            shown == ["a", "b", "c1", "keep", "run", "slow"],
            format!("{shown:?}"),
        );
        e.select(&["keep"]);
    }));
    v.push(frames(1));
    v.push(vfs(|_, e| {
        let on = [Cmd::Rename, Cmd::Delete, Cmd::Cut, Cmd::Copy].map(|cmd| enabled(e, cmd));
        e.check(
            "A node whose type allows nothing cannot be renamed, deleted, cut or copied",
            on == [false; 4],
            format!("{on:?}"),
        );
        e.select(&["c1"]);
    }));
    v.push(frames(1));
    v.push(vfs(|_, e| {
        let on = [Cmd::Rename, Cmd::Delete, Cmd::Cut, Cmd::Copy, Cmd::NewFolder].map(|cmd| enabled(e, cmd));
        let new = e.read(|r, cx| r.bench_creatable(cx));
        let ok = on == [true; 5] && new == ["Shelf", "Card"];
        e.check(
            "The capabilities of a node's type turn its commands on, New lists the container's types",
            ok,
            format!("{on:?} {new:?}"),
        );
    }));
}

fn activate(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|_, e| {
        e.select(&["run"]);
        e.run(Cmd::Open);
    }));
    v.push(until(Duration::from_secs(10), |s, _| logged(s, "activated run Default")));
    v.push(vfs(|s, e| {
        let ok = logged(s, "activated run Default") && e.active_path() == at(&[]);
        e.check("Enter on a node its plugin activates hands it to the plugin", ok, ops_log(s));
        e.run(Cmd::EnterAddress);
    }));
    v.push(frames(2));
    v.push(vfs(|_, e| {
        e.root(|r, _, cx| r.bench_address_text("memops://run", cx));
        e.press("enter");
    }));
    let twice = |s: &State| events(s).lines().filter(|l| *l == "activated run Default").count() == 2;
    v.push(until(Duration::from_secs(10), move |s, _| twice(s)));
    v.push(vfs(move |s, e| {
        let ok = twice(s) && e.active_path() == at(&[]);
        e.check("A typed address of a node that is no container activates it", ok, ops_log(s));
        e.root(|r, _, cx| r.run_plugin_command(OPEN, None, cx));
    }));
    let thrice = |s: &State| events(s).lines().filter(|l| *l == "activated run Default").count() == 3;
    v.push(until(Duration::from_secs(10), move |s, _| thrice(s)));
    v.push(vfs(move |s, e| {
        e.check("A plugin's open of a node that is no container activates it", thrice(s), ops_log(s));
    }));
    v.push(frames(2));
}

fn rename_and_new(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|_, e| {
        e.select(&["c1"]);
        e.run(Cmd::Rename);
    }));
    v.push(frames(2));
    v.push(vfs(|_, e| {
        let target = rename_target(e);
        e.check("F2 renames a node inline", target.as_deref() == Some("c1"), format!("{target:?}"));
    }));
    type_name(v, "c2");
    v.push(until(Duration::from_secs(10), |_, e| has(e, "c2")));
    v.push(vfs(|s, e| {
        let (shown, _, selected) = e.list_names();
        let ok = !shown.contains(&"c1".to_owned()) && selected == ["c2"] && logged(s, "renamed c1 c2");
        e.check("The plugin renames the node, the list follows and selects it", ok, format!("{shown:?} {selected:?}"));
        e.run(Cmd::Rename);
    }));
    type_name(v, "a");
    v.push(until(Duration::from_secs(10), |_, e| e.list_messages().0.is_some_and(|m| m.contains("already exists"))));
    v.push(vfs(|_, e| {
        let message = e.list_messages().0;
        let ok = message.as_deref() == Some("An item with this name already exists.") && has(e, "c2");
        e.check("A name the plugin refuses shows its reason", ok, format!("{message:?}"));
        e.run(Cmd::NewFolder);
    }));
    v.push(frames(2));
    v.push(vfs(|_, e| {
        let target = rename_target(e);
        e.check(
            "New starts with the name of the container's node type",
            target.as_deref() == Some("Shelf"),
            format!("{target:?}"),
        );
    }));
    type_name(v, "s1");
    v.push(until(Duration::from_secs(10), |_, e| has(e, "s1")));
    v.push(vfs(|s, e| {
        let ok = !has(e, "Shelf") && logged(s, "created shelf s1");
        e.check("The plugin creates the node with the typed name", ok, format!("{:?}", names(e)));
    }));
}

fn clipboard(v: &mut Vec<StepFn<State>>) {
    go(v, at(&["a"]));
    v.push(vfs(|_, e| {
        e.select(&["a1"]);
        e.run(Cmd::Copy);
    }));
    go(v, at(&["b"]));
    v.push(vfs(|_, e| {
        let on = enabled(e, Cmd::Paste);
        e.check("Copied nodes can be pasted into a container of their root", on, "");
        e.run(Cmd::Paste);
    }));
    v.push(until(Duration::from_secs(10), |_, e| has(e, "a1")));
    v.push(vfs(|s, e| {
        e.check("The plugin copies the nodes", logged(s, "copied a/a1 to b"), ops_log(s));
        e.select(&["a1"]);
        e.run(Cmd::Cut);
    }));
    go(v, at(&[]));
    v.push(vfs(|_, e| e.run(Cmd::Paste)));
    v.push(until(Duration::from_secs(10), |_, e| has(e, "a1")));
    v.push(vfs(|s, e| {
        let ok = logged(s, "moved b/a1 to ") && !enabled(e, Cmd::Paste);
        e.check("The plugin moves cut nodes, which are pasted once", ok, ops_log(s));
    }));
}

fn search(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|_, e| the_list(e, |l, cx| l.find_for_plugin(Scope::Subfolders, "match", cx))));
    v.push(until(Duration::from_secs(10), |_, e| e.list_loaded() && names(e) == ["match-a"]));
    v.push(vfs(|_, e| {
        let searched = e.read(|r, cx| r.active_list().is_some_and(|l| l.read(cx).is_container_searched()));
        let ok = searched && names(e) == ["match-a"];
        e.check("The plugin searches its container below the shown level", ok, format!("{:?}", names(e)));
        the_list(e, |l, cx| l.clear_find(cx));
    }));
    v.push(until(Duration::from_secs(10), |_, e| e.list_loaded() && has(e, "a")));
}

fn delete(v: &mut Vec<StepFn<State>>) {
    let card = |e: &Env| e.shared().plugins.notes.operations().next().map(|c| (c.id, c.paused));
    v.push(vfs(|_, e| {
        e.select(&["slow"]);
        e.run(Cmd::Delete);
    }));
    v.push(until(Duration::from_secs(10), move |_, e| card(e).is_some()));
    v.push(vfs(move |_, e| {
        let shown = card(e);
        e.check("A delete into the plugin's trash that reports progress has a card", shown.is_some(), "");
        if let Some((id, _)) = shown {
            e.shared_mut(|s| s.plugins.pause_operation(id, true));
        }
    }));
    v.push(until(Duration::from_secs(10), |s, _| logged(s, "paused delete")));
    v.push(vfs(move |_, e| {
        let shown = card(e);
        e.check("Pause on the card goes to the plugin", shown.is_some_and(|(_, paused)| paused), format!("{shown:?}"));
        if let Some((id, _)) = shown {
            e.shared_mut(|s| s.plugins.pause_operation(id, false));
        }
    }));
    v.push(until(Duration::from_secs(20), |s, e| logged(s, "trashed slow") && !has(e, "slow")));
    v.push(frames(2));
    v.push(vfs(move |s, e| {
        let ok = logged(s, "resumed delete") && card(e).is_none() && !has(e, "slow");
        e.check("The resumed delete ends, its card goes and the node leaves the list", ok, ops_log(s));
        e.select(&["s1"]);
        e.run(Cmd::DeletePermanently);
    }));
    v.push(until(Duration::from_secs(10), |_, e| e.read(|r, _| r.bench_confirm_open())));
    v.push(vfs(|_, e| e.key("enter")));
    v.push(until(Duration::from_secs(10), |_, e| !has(e, "s1")));
    v.push(vfs(|s, e| {
        e.check("A final delete asks first, then the plugin deletes", logged(s, "deleted s1"), ops_log(s));
    }));
}

pub fn steps(v: &mut Vec<StepFn<State>>) {
    gates(v);
    activate(v);
    rename_and_new(v);
    clipboard(v);
    search(v);
    delete(v);
    v.push(vfs(|s, e| {
        let root = s.root.clone();
        e.root(|r, _, cx| r.go(root, cx));
    }));
    v.push(until(Duration::from_secs(10), |s, e| Path::new(&e.active_path()) == s.root && e.list_loaded()));
}

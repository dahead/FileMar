//! The plugins self-test's part for 26.6 with the fixture: the calls that took the place of the structs with
//! several purposes, in the running app. In a real folder the fixture sets the three parts of the folder's data
//! (a mark, the values of a size field, the status text) – the field is a column there and its values show as
//! sizes –, selects by pattern, all, none, invert and by path, sorts the list, groups and pins the tab, and
//! starts a file operation whose end comes back as an event. Its own work is a job with a card until it ends it,
//! and a cancelled one says so. A list of nodes is read as nodes and refuses to be read as files. A navigation
//! pane section shows the children of the fixture's root, and a context menu entry is for its files only.

use super::super::check::{Env, StepFn, frames};
use super::plugins::State;
use super::plugins_vfs_list::{at, go, level, names, until, vfs};
use crate::plugins::registry::MenuTarget;
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

/// The file the fixture writes each call's answer to.
const REPORT: &str = "recut.txt";
const SIZE: &str = "recut-size";

fn report(s: &State) -> HashMap<String, String> {
    let text = std::fs::read_to_string(s.vfs_storage.join(REPORT)).unwrap_or_default();
    text.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.to_owned(), v.to_owned())).collect()
}

fn run(e: &mut Env, command: &'static str) {
    e.root(|r, _, cx| r.run_plugin_command(command, None, cx));
}

/// The fixture's progress card: its fraction and text.
fn card(e: &Env) -> Option<(Option<f32>, String)> {
    let cards = &e.shared().plugins.notes.progress;
    cards.iter().find(|c| c.title == "Recut work").map(|c| (c.fraction, c.text.clone()))
}

pub fn steps(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|s, _| {
        let folder = s.dir("recut");
        let _ = std::fs::create_dir_all(&folder);
        for (name, text) in [("a.txt", "one"), ("b.txt", "two"), ("c.md", "three")] {
            let _ = std::fs::write(folder.join(name), text);
        }
        let _ = std::fs::remove_file(s.vfs_storage.join(REPORT));
    }));
    v.push(vfs(|s, e| {
        let folder = s.dir("recut");
        e.root(|r, _, cx| r.go(folder, cx));
    }));
    v.push(until(Duration::from_secs(10), |s, e| e.active_path() == s.dir("recut") && e.list_loaded()));
    v.push(frames(2));
    v.push(vfs(|_, e| run(e, "plugin.vfs.recut")));
    v.push(until(Duration::from_secs(30), |s, _| report(s).contains_key("done")));
    v.push(frames(3));
    v.push(vfs(real_folder));
    v.push(until(Duration::from_secs(10), |s, _| report(s).contains_key("ended")));
    v.push(vfs(|s, e| {
        let ended = report(s).get("ended").cloned().unwrap_or_default();
        let made = s.dir("recut").join("made").is_dir();
        e.check("A file operation is a job whose end comes as an event", ended == "Done 0" && made, ended);
    }));
    contributions(v);
    work(v);
    node_list(v);
}

/// What the fixture's calls answered and what filemar shows of them in the real folder.
fn real_folder(s: &mut State, e: &mut Env) {
    let report = report(s);
    let got = |name: &str| report.get(name).map_or("", String::as_str);
    let parts = [got("marks"), got("values"), got("status")];
    e.check("The parts of a folder's data are taken one by one", parts == ["()"; 3], parts.join(" "));
    let folder = s.dir("recut");
    let data = e.shared().plugins.folders.get(&folder);
    let cell = data.as_ref().and_then(|d| d.cell("vfs", SIZE, "a.txt").map(ToString::to_string));
    let marked = data.as_ref().is_some_and(|d| d.marks("vfs", "recut-state", "a.txt").count() == 1);
    let status = data.as_ref().map(|d| d.statuses().collect::<Vec<_>>().join("|")).unwrap_or_default();
    // Other plugins may have a status text for the folder too.
    let ok = cell.as_deref() == Some("1536") && marked && status.split('|').any(|s| s == "recut status");
    let detail = format!("{cell:?} {marked} {status:?}");
    e.check("Items named by their full path get a mark, a value and the folder its status", ok, detail);
    let columns = level(e).columns;
    let has = |id: &str| columns.iter().any(|c| c == &format!("plugin.vfs.{id}"));
    let ok = has(SIZE) && has("recut-state") && !has("rows");
    e.check("A field is a column of a real folder where it has values", ok, columns.join(", "));
    let selecting = [got("pattern"), got("invert"), got("all"), got("none"), got("items"), got("elsewhere")];
    // Inverting touches every item the list shows.
    let ok = selecting == ["2", "3", "3", "()", "1", "error 3"];
    e.check("Each way of selecting reports what it matched", ok, selecting.join(" "));
    let selected = e.list_names().2;
    e.check("Selecting by path selects the items the list shows", selected == ["b.txt"], selected.join(", "));
    let files: Vec<String> = names(e).into_iter().filter(|n| n.contains('.')).collect();
    let ok = got("sort") == "()" && files == ["c.md", "b.txt", "a.txt"];
    e.check("A list is sorted by a call of its own", ok, files.join(", "));
    let tab = [got("filter"), got("group"), got("rename"), got("ungroup"), got("pin")];
    let ok = tab == ["()", "true", "()", "()", "()"];
    e.check("A tab is grouped, its group renamed, and pinned by calls of their own", ok, tab.join(" "));
    e.check("A file operation starts as a job", got("operation") == "true", got("operation"));
}

/// The node section and the menu entry for nodes.
fn contributions(v: &mut Vec<StepFn<State>>) {
    let section = |e: &Env| {
        let sections = e.shared().plugins.places.sections();
        sections.iter().find(|s| s.plugin == "vfs" && s.id == "recut-section").cloned()
    };
    v.push(until(Duration::from_secs(10), move |_, e| section(e).is_some_and(|s| !s.entries.is_empty())));
    v.push(vfs(move |_, e| {
        let found = section(e);
        let labels: Vec<String> = found.iter().flat_map(|s| s.entries.iter().map(|e| e.label.to_string())).collect();
        let nodes = found.as_ref().is_some_and(|s| s.entries.iter().all(|e| e.node_type.is_some()));
        let docs = found.as_ref().and_then(|s| s.entries.iter().find(|e| e.label.as_ref() == "docs").cloned());
        let docs = docs.is_some_and(|d| d.path == at(&["docs"]) && d.node_type.as_deref() == Some("folder"));
        // The hidden node of the root is left out.
        let ok = nodes && docs && !labels.iter().any(|l| l == ".hidden");
        e.check("A navigation pane section shows the children of a plugin's node", ok, labels.join(", "));
        let commands = |types: &[&str]| -> Vec<String> {
            let target = MenuTarget::Nodes { plugin: "vfs", types };
            e.shared().plugins.contributions.menu_commands(target).iter().map(|c| c.id.clone()).collect()
        };
        let (files, folders) = (commands(&["file", "file"]), commands(&["file", "folder"]));
        let ok = files == ["recut-menu"] && folders.is_empty();
        e.check("A context menu entry for nodes is for the node types it names", ok, format!("{files:?} {folders:?}"));
    }));
}

/// The plugin's own work: a job with a card.
fn work(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|_, e| run(e, "plugin.vfs.recut-work")));
    v.push(until(Duration::from_secs(10), |_, e| card(e).is_some_and(|(_, text)| text == "half")));
    v.push(vfs(|s, e| {
        let (shown, answered) = (card(e), report(s).get("work").cloned().unwrap_or_default());
        let ok = shown == Some((Some(0.5), "half".to_owned())) && answered == "()";
        e.check("Work a plugin starts is a job with a card and its progress", ok, format!("{shown:?} {answered}"));
        run(e, "plugin.vfs.recut-end");
    }));
    v.push(until(Duration::from_secs(10), |_, e| card(e).is_none()));
    v.push(vfs(|s, e| {
        let end = report(s).get("end").cloned().unwrap_or_default();
        e.check("The plugin ends its job and the card goes", card(e).is_none() && end == "()", end);
        run(e, "plugin.vfs.recut-work");
    }));
    v.push(until(Duration::from_secs(10), |_, e| card(e).is_some()));
    v.push(vfs(|_, e| {
        // The user's Cancel on the card.
        let id = e.shared().plugins.notes.progress.iter().find(|c| c.title == "Recut work").map(|c| c.id);
        if let Some(id) = id {
            e.shared_mut(|s| s.plugins.cancel_progress("vfs", id));
        }
    }));
    v.push(until(Duration::from_secs(10), |s, e| report(s).contains_key("cancelled") && card(e).is_none()));
    v.push(vfs(|s, e| {
        let cancelled = report(s).get("cancelled").cloned().unwrap_or_default();
        let ok = cancelled == "()" && card(e).is_none();
        e.check("A cancelled job reaches the plugin as an event, and the plugin ends it", ok, cancelled);
    }));
}

/// A list of nodes read as nodes.
fn node_list(v: &mut Vec<StepFn<State>>) {
    go(v, at(&[]));
    v.push(vfs(|_, e| run(e, "plugin.vfs.recut-nodes")));
    v.push(until(Duration::from_secs(10), |s, _| report(s).contains_key("files")));
    v.push(vfs(|s, e| {
        let report = report(s);
        let (nodes, files) = (report.get("nodes").cloned().unwrap_or_default(), report.get("files").cloned());
        let shown = names(e).len();
        let ok = nodes.starts_with(&format!("vfs {shown} ")) && nodes.contains("\"folder\"");
        e.check("A list of nodes is read as nodes with their types and values", ok, &nodes);
        let ok = files.as_deref() == Some("error 4");
        e.check("A list of nodes is no list of files", ok, files.unwrap_or_default());
    }));
    v.push(vfs(|s, e| {
        let root = s.root.clone();
        e.root(|r, _, cx| r.go(root, cx));
    }));
    v.push(until(Duration::from_secs(10), |s, e| Path::new(&e.active_path()) == s.root && e.list_loaded()));
}

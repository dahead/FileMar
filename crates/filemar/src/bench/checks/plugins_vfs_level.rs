//! The plugins self-test's part for 26.11 with the fixture's root `memui://`, whose profile decides filemar's UI:
//! only the commands it names are shown and run (window commands always), New and Delete run the plugin's commands
//! under its titles, the context menus hold the plugin's entries in its submenus, the menu bar its entry in Tools ▸
//! Export, the command bar its buttons (one with a drop-down) and the status bar its item – and outside the level
//! none of them but the plugin's items no profile names. Nodes and the shown container become favorites.

use super::super::check::{Env, StepFn, frames};
use super::plugins::State;
use super::plugins_vfs_list::{events, go, until, vfs};
use crate::commands::{Cmd, Menu};
use filemar_core::chain;
use std::path::PathBuf;
use std::time::Duration;

fn at(ids: &[&str]) -> PathBuf {
    PathBuf::from(chain::path("vfs", "ui", ids))
}

fn logged(s: &State, start: &str) -> usize {
    events(s).lines().filter(|l| l.starts_with(start)).count()
}

fn shown(e: &Env, cmd: Cmd) -> bool {
    e.read(|r, cx| r.command_shown(cmd, cx))
}

fn favorites(e: &Env) -> Vec<(String, String, String)> {
    let nodes = &e.shared().settings.favorite_nodes;
    nodes.iter().map(|f| (f.path.clone(), f.label.clone(), f.node_type.clone())).collect()
}

fn commands(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|_, e| {
        let named = shown(e, Cmd::Copy) && shown(e, Cmd::Refresh) && shown(e, Cmd::Properties);
        let window = shown(e, Cmd::NewTab) && shown(e, Cmd::Back) && shown(e, Cmd::Settings);
        let hidden = !shown(e, Cmd::Cut) && !shown(e, Cmd::Rename) && !shown(e, Cmd::SelectAll);
        let off = !e.read(|r, cx| r.command_enabled(Cmd::Cut, cx));
        e.check(
            "A level shows the commands its profile names and the window's, hides the others and their shortcuts",
            named && window && hidden && off,
            format!("{named} {window} {hidden} {off}"),
        );
        let titles = e.read(|r, cx| (r.command_text(Cmd::NewFolder, cx), r.command_text(Cmd::Delete, cx)));
        let ok = shown(e, Cmd::NewFolder) && titles.0 == "New share" && titles.1 == "Drop table";
        e.check("Commands the plugin takes over are shown with its titles", ok, format!("{titles:?}"));
        let edit = e.root(|r, w, cx| r.bench_bar_menu(Menu::Edit, w, cx)).unwrap_or_default();
        let tools = e.root(|r, w, cx| r.bench_bar_menu(Menu::Tools, w, cx)).unwrap_or_default();
        let ok = !edit.iter().any(|x| x == "Cut") && tools.iter().any(|x| x == "Export[UI menu bar]");
        e.check(
            "The menu bar leaves out what the level does not offer and holds its plugin's entry",
            ok,
            format!("{edit:?} {tools:?}"),
        );
        let menu = e.root(|r, w, cx| r.bench_list_menu(w, cx)).unwrap_or_default();
        let has = |x: &str| menu.iter().any(|m| m == x);
        let ok =
            has("New share") && has("UI background") && has("Refresh") && !has("Paste") && !has("Open in terminal");
        e.check("The background's menu holds the level's commands and its plugin's entry", ok, format!("{menu:?}"));
        e.run(Cmd::NewFolder);
    }));
    v.push(until(Duration::from_secs(10), |s, _| logged(s, "ui ui-new ") == 1));
    v.push(vfs(|s, e| {
        e.check("New runs the plugin's command in the level", logged(s, "ui ui-new ") == 1, events(s));
        e.select(&["t1"]);
    }));
    v.push(frames(2));
    v.push(vfs(|_, e| {
        let menu = e.root(|r, w, cx| r.bench_list_menu(w, cx)).unwrap_or_default();
        let has = |x: &str| menu.iter().any(|m| m == x);
        let ok =
            has("Drop table") && has("Export[CSV,Text[TXT]]") && has("Properties") && !has("Cut") && !has("Rename");
        e.check(
            "The menu of a node holds the level's commands and its plugin's entries in their submenus",
            ok,
            format!("{menu:?}"),
        );
        e.run(Cmd::Delete);
    }));
    v.push(until(Duration::from_secs(10), |s, _| logged(s, "ui ui-drop  t1") == 1));
    v.push(vfs(|s, e| {
        let ok = logged(s, "ui ui-drop  t1") == 1;
        e.check("Delete runs the plugin's command on the level and the selected nodes", ok, events(s));
    }));
}

fn items(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|_, e| {
        let buttons = e.read(|r, cx| r.bench_plugin_buttons(cx));
        let status = e.read(|r, cx| r.bench_status_items(cx));
        let ok = buttons == ["vfs/ui-button", "vfs/ui-more"] && status == ["vfs/ui-status"];
        e.check(
            "A level shows only the buttons and status bar items its profile names",
            ok,
            format!("{buttons:?} {status:?}"),
        );
        let drop = e.root(|r, _, cx| r.bench_dropdown("vfs", "ui-actions", cx)).unwrap_or_default();
        e.check("A button's drop-down holds the entries of its menu", drop == ["UI drop-down"], format!("{drop:?}"));
    }));
}

fn favorite(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|_, e| {
        e.select(&["t1"]);
        e.run(Cmd::AddToFavorites);
        let node = (at(&["t1"]).to_string_lossy().into_owned(), "t1".to_owned(), "ui-table".to_owned());
        e.check(
            "A selected node becomes a favorite with its label and type",
            favorites(e).contains(&node),
            format!("{:?}", favorites(e)),
        );
        e.run(Cmd::RemoveFromFavorites);
        e.select(&[]);
        e.run(Cmd::ToggleFavorite);
        let root = at(&[]).to_string_lossy().into_owned();
        let ok = favorites(e).iter().map(|f| &f.0).eq([&root]);
        e.check("The star keeps the shown container as a favorite", ok, format!("{:?}", favorites(e)));
        e.run(Cmd::ToggleFavorite);
        e.check("The star again takes it away", favorites(e).is_empty(), format!("{:?}", favorites(e)));
    }));
}

/// Another level shows what its own profile offers and none of the first level's items; a real folder shows the
/// plugin's items that no profile names.
fn outside(v: &mut Vec<StepFn<State>>) {
    go(v, PathBuf::from(chain::path("vfs", "db", &[] as &[&str])));
    v.push(vfs(|_, e| {
        let buttons = e.read(|r, cx| r.bench_plugin_buttons(cx));
        let status = e.read(|r, cx| r.bench_status_items(cx));
        let tools = e.root(|r, w, cx| r.bench_bar_menu(Menu::Tools, w, cx)).unwrap_or_default();
        let ok = shown(e, Cmd::Cut)
            && buttons.is_empty()
            && status.is_empty()
            && !tools.iter().any(|t| t.starts_with("Export["));
        e.check(
            "Another level shows what its own profile offers and none of the first level's items",
            ok,
            format!("{buttons:?} {status:?} {tools:?}"),
        );
    }));
    v.push(vfs(|s, e| {
        let folder = s.dir("recut");
        e.root(|r, _, cx| r.go(folder, cx));
    }));
    v.push(until(Duration::from_secs(10), |s, e| e.active_path() == s.dir("recut") && e.list_loaded()));
    v.push(frames(2));
    v.push(vfs(|_, e| {
        let buttons = e.read(|r, cx| r.bench_plugin_buttons(cx));
        let status = e.read(|r, cx| r.bench_status_items(cx));
        let ok = buttons.iter().any(|b| b == "vfs/ui-global")
            && !buttons.iter().any(|b| b == "vfs/ui-button")
            && status.iter().any(|s| s == "vfs/ui-global-status")
            && !status.iter().any(|s| s == "vfs/ui-status");
        e.check(
            "A real folder shows the plugin's items no profile names, and none a profile names",
            ok,
            format!("{buttons:?} {status:?}"),
        );
    }));
}

pub fn steps(v: &mut Vec<StepFn<State>>) {
    go(v, at(&[]));
    commands(v);
    items(v);
    favorite(v);
    outside(v);
}

//! The plugins self-test's part for 26.12 with the fixture's root `memsurf://` and its surfaces: a level whose
//! profile names no view of filemar's shows the plugin's view of nodes with their column; the View menu offers the
//! plugin's views only; the plugins hear where their surfaces show; a widget view checks typed values with the
//! plugin, a button sends every value and the plugin's answer – a value, a control turned off, the results shown in
//! the list – reaches the window; the tree in the navigation pane expands and tells its selection; in a real folder
//! filemar's view stays, the plugin's view for folders comes in addition and the preview pane gets the plugin's page.

use super::super::check::{Env, StepFn, frames};
use super::plugins::State;
use super::plugins_vfs_list::{events, go, until, vfs};
use crate::commands::{Cmd, Menu};
use crate::surface::SurfaceView;
use filemar_core::chain;
use filemar_core::settings::ViewMode;
use gpui::Entity;
use std::path::PathBuf;
use std::time::Duration;

fn at(ids: &[&str]) -> PathBuf {
    PathBuf::from(chain::path("vfs", "surf", ids))
}

fn logged(s: &State, line: &str) -> bool {
    events(s).lines().any(|l| l == line)
}

fn surface(e: &mut Env, id: &str) -> Option<Entity<SurfaceView>> {
    e.root(|r, _, _| r.bench_surface(id)).flatten()
}

/// The rows a node surface shows.
fn rows(e: &mut Env, id: &str) -> Vec<String> {
    let Some(view) = surface(e, id) else { return Vec::new() };
    e.root(|_, _, cx| view.read(cx).bench_rows()).unwrap_or_default()
}

/// Does `f` in the surface `id`.
fn with<R: Default>(
    e: &mut Env,
    id: &str,
    f: impl FnOnce(&mut SurfaceView, &mut gpui::Context<SurfaceView>) -> R,
) -> R {
    let Some(view) = surface(e, id) else { return R::default() };
    e.root(|_, _, cx| view.update(cx, f)).unwrap_or_default()
}

fn view_of(e: &Env) -> Option<String> {
    e.read(|r, cx| r.bench_view_surface(cx))
}

fn level(v: &mut Vec<StepFn<State>>) {
    go(v, at(&[]));
    v.push(until(Duration::from_secs(10), |_, e| rows(e, "surf-tables").len() == 3));
    v.push(vfs(|s, e| {
        let shown = view_of(e);
        let rows = rows(e, "surf-tables");
        e.check(
            "A level whose profile names no view of filemar's shows the plugin's first view, with its nodes",
            shown.as_deref() == Some("surf-tables") && rows == ["db1", "db2", "results"],
            format!("{shown:?} {rows:?}"),
        );
        let view = e.root(|r, w, cx| r.bench_bar_menu(Menu::View, w, cx)).unwrap_or_default();
        let ok = view.iter().any(|x| x == "Tables")
            && view.iter().any(|x| x == "Query")
            && !view.iter().any(|x| x == "Details");
        e.check("The View menu offers the level's views: the plugin's, none of filemar's", ok, format!("{view:?}"));
        let (panes, pages) = e.read(|r, cx| r.bench_surface_places(cx));
        let ok = panes == ["surf-tree"] && pages == ["surf-info"];
        e.check("The level offers the pane and the preview page its profile names", ok, format!("{panes:?} {pages:?}"));
        let _ = s;
    }));
    v.push(until(Duration::from_secs(10), |s, _| logged(s, "surf shown surf-tables /")));
    v.push(vfs(|s, e| {
        let ok = logged(s, "surf shown surf-tables /") && logged(s, "surf shown surf-tree /");
        e.check("The plugin hears where its surfaces show", ok, events(s));
        e.root(|r, w, cx| r.bench_pick_view(Some("surf-query"), w, cx));
    }));
    v.push(frames(2));
}

fn widgets(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|_, e| {
        let shown = view_of(e);
        let sql = with(e, "surf-query", |s, cx| s.bench_value("sql", cx));
        e.check(
            "Picked in the View menu, the plugin's view of controls shows with its values",
            shown.as_deref() == Some("surf-query") && sql == Some(("select 1".to_owned(), true)),
            format!("{shown:?} {sql:?}"),
        );
        with(e, "surf-query", |s, cx| s.bench_type("sql", "select bad", cx));
    }));
    v.push(until(Duration::from_secs(10), |_, e| with(e, "surf-query", |s, cx| s.bench_problem(cx)).is_some()));
    v.push(vfs(|s, e| {
        let problem = with(e, "surf-query", |s, cx| s.bench_problem(cx));
        let ok = logged(s, "surf changed sql select bad") && problem.as_deref().is_some_and(|p| p.contains("No bad"));
        e.check("A typed value reaches the plugin, and its error turns the buttons off", ok, format!("{problem:?}"));
        with(e, "surf-query", |s, cx| s.bench_type("limit", "500", cx));
        with(e, "surf-query", |s, cx| s.bench_type("sql", "select 7", cx));
    }));
    v.push(until(Duration::from_secs(10), |s, _| logged(s, "surf changed sql select 7")));
    v.push(frames(2));
    v.push(vfs(|_, e| {
        let problem = with(e, "surf-query", |s, cx| s.bench_problem(cx));
        let ok = problem.as_deref().is_some_and(|p| p.starts_with("Limit"));
        e.check("filemar checks a number's range itself", ok, format!("{problem:?}"));
        with(e, "surf-query", |s, cx| s.bench_type("limit", "5", cx));
        with(e, "surf-query", |s, cx| s.bench_press("run", cx));
    }));
    v.push(until(Duration::from_secs(10), |s, e| {
        logged(s, "surf run sql=select 7 limit=5") && e.active_path() == at(&["results"])
    }));
    v.push(until(Duration::from_secs(10), |_, e| e.list_loaded()));
    v.push(frames(2));
    v.push(vfs(|s, e| {
        let ok = logged(s, "surf run sql=select 7 limit=5");
        e.check("A button sends every value to the plugin", ok, events(s));
        let mut names = e.list_names().0;
        names.sort();
        let shown = view_of(e);
        let ok = shown.is_none() && names == ["select 7 #1", "select 7 #2"];
        e.check(
            "The plugin shows the result in the list: a level offering filemar's view",
            ok,
            format!("{shown:?} {names:?}"),
        );
        let run = with(e, "surf-query", |s, cx| s.bench_value("run", cx));
        e.check("The plugin turns a control off", run.as_ref().is_some_and(|(_, on)| !on), format!("{run:?}"));
    }));
}

fn tree(v: &mut Vec<StepFn<State>>) {
    go(v, at(&[]));
    v.push(until(Duration::from_secs(10), |_, e| rows(e, "surf-tree").len() == 3));
    v.push(vfs(|_, e| with(e, "surf-tree", |s, cx| s.bench_expand("db1", cx))));
    v.push(until(Duration::from_secs(10), |_, e| rows(e, "surf-tree").len() == 5));
    v.push(vfs(|_, e| {
        let rows = rows(e, "surf-tree");
        let ok = rows == ["db1", "  Table a", "  Table b", "db2", "results"];
        e.check("A node in the navigation pane's tree expands into its children", ok, format!("{rows:?}"));
        with(e, "surf-tree", |s, cx| s.bench_select("Table b", cx));
    }));
    v.push(until(Duration::from_secs(10), |s, _| logged(s, "surf selection surf-tree 1 /db1/b")));
    v.push(vfs(|s, e| {
        e.check(
            "The plugin hears the selection of its surface",
            logged(s, "surf selection surf-tree 1 /db1/b"),
            events(s),
        );
    }));
}

fn folder(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|s, e| {
        let folder = s.dir("recut");
        e.root(|r, _, cx| r.go(folder, cx));
    }));
    v.push(until(Duration::from_secs(10), |s, e| e.active_path() == s.dir("recut") && e.list_loaded()));
    v.push(frames(2));
    v.push(vfs(|_, e| {
        let shown = view_of(e);
        let view = e.root(|r, w, cx| r.bench_bar_menu(Menu::View, w, cx)).unwrap_or_default();
        let ok = shown.as_deref() == Some("surf-query")
            && view.iter().any(|x| x == "Details")
            && view.iter().any(|x| x == "Query")
            && !view.iter().any(|x| x == "Tables");
        e.check(
            "A real folder offers filemar's views and the plugin's for folders; the tab keeps the view picked",
            ok,
            format!("{shown:?} {view:?}"),
        );
        e.run(Cmd::View(ViewMode::Details));
    }));
    v.push(frames(2));
    v.push(vfs(|s, e| {
        let shown = view_of(e);
        e.check("One of filemar's views ends the plugin's view of the tab", shown.is_none(), format!("{shown:?}"));
        let preview = e.shared().settings.show_preview;
        s.surface_preview = preview;
        if !preview {
            e.run(Cmd::PreviewPane);
        }
        e.root(|r, _, cx| r.bench_pick_page(1, cx));
    }));
    v.push(frames(2));
    v.push(until(Duration::from_secs(10), |s, _| events(s).lines().any(|l| l.starts_with("surf shown surf-info "))));
    v.push(vfs(|s, e| {
        let info = with(e, "surf-info", |s, cx| s.bench_value("info", cx));
        let ok = info.as_ref().is_some_and(|(v, _)| v == "ran select 7");
        e.check("The preview pane shows the plugin's page with the value the plugin set", ok, format!("{info:?}"));
        e.root(|r, _, cx| r.bench_pick_page(0, cx));
        if !s.surface_preview {
            e.run(Cmd::PreviewPane);
        }
    }));
}

pub fn steps(v: &mut Vec<StepFn<State>>) {
    level(v);
    widgets(v);
    tree(v);
    folder(v);
}

//! 26.12: surfaces – the root `surf` with the scheme `memsurf` and the separator `/`:
//!
//! - node types: `surf-root` (the root), `surf-db` (a database: a container whose tables expand in a tree),
//!   `surf-table` (a node of the plugin's own) and `surf-results` (the container `results`, the last query's rows);
//!   the top holds `db1` (tables `a`, `b`), `db2` (table `c`) and `results`; the field `surf-rows` (a number);
//! - the profile `surf-level` (described by the top; the root's own is `surf-plain`) names no view of filemar's, so its levels show the view `surf-tables` first; it
//!   offers the views `surf-tables` and `surf-query`, the pane `surf-tree` and the preview page `surf-info`. The
//!   profile `surf-result-level` (described by `results`) offers Details and none of the surfaces;
//! - surfaces: `surf-tables` (a view of the top's children with the column Rows, roots only), `surf-query` (a view:
//!   the editor `sql`, the number `limit` 1–100, the button `run`; folders and roots), `surf-tree` (a pane of the
//!   navigation pane: the top's children as a tree; folders and roots) and `surf-info` (a page of the preview pane:
//!   the live text `info` and a note; folders and roots).
//!
//! `run` logs `surf run sql=<sql> limit=<limit>` to `events.txt`, sets `info` to `ran <sql>`, turns `run` off and
//! shows `results` in the window it was pressed in, whose rows are `<sql> #1` and `#2`. A change of a control is
//! logged as `surf changed <control> <value>`; a value with "bad" in it gets the error "No bad". Where a surface
//! shows is logged as `surf shown <surface> <folder chain or real path>` and `surf hidden <surface>`, a selection
//! as `surf selection <surface> <count> <focused chain>`.

use crate::fs::log;
use filemar_plugin_api::{
    Address, Answer, Children, ChildrenRequest, Control, ControlKind, DescribeRequest, Description, Error, Event,
    Field, FieldKind, Host, NavTarget, Node, ResolveRequest, NodeLayout, NodeSurface, NodeType, Profile, Root, Surface, SurfaceContent,
    SurfacePlace, SurfaceTargets, Value,
};
use std::sync::Mutex;

pub const ROOT: &str = "surf";

/// The last query run.
static QUERY: Mutex<String> = Mutex::new(String::new());

pub fn register(host: &Host) -> Result<(), Error> {
    let node_type = |id, label, container| NodeType { id, label, container, ..NodeType::default() };
    host.register_node_type(&node_type("surf-root", "Server", true))?;
    host.register_node_type(&node_type("surf-db", "Database", true))?;
    host.register_node_type(&node_type("surf-table", "Table", false))?;
    host.register_node_type(&node_type("surf-results", "Results", true))?;
    let rows = Field { id: "surf-rows", title: "Rows", kind: FieldKind::Number, ..Field::default() };
    host.register_field(&rows)?;
    host.register_profile(&Profile { id: "surf-plain", fields: &["surf-rows"], ..Profile::default() })?;
    // The root first (a node surface names it), with a plain profile; the top describes itself with the profile
    // that names the surfaces, registered once they are.
    host.register_root(&Root {
        id: ROOT,
        title: "Surfaces",
        scheme: "memsurf",
        separator: "/",
        node_type: "surf-root",
        profile: "surf-plain",
        ..Root::default()
    })?;
    let top = || NodeSurface { node: Address::root(ROOT), profile: "surf-plain", layout: NodeLayout::List };
    let (roots, both) = (SurfaceTargets { roots: true, folders: false }, SurfaceTargets { roots: true, folders: true });
    let surface = |id, title, place, content, targets| Surface { id, title, icon: "", place, content, targets };
    host.register_surface(&surface("surf-tables", "Tables", SurfacePlace::View, SurfaceContent::Nodes(top()), roots))?;
    let query = [
        Control { id: "sql", kind: ControlKind::Editor, label: "Query", value: "select 1", ..Control::default() },
        Control {
            id: "limit",
            kind: ControlKind::Number { range: Some((1.0, 100.0)) },
            label: "Limit",
            value: "10",
            required: true,
            ..Control::default()
        },
        Control { id: "run", kind: ControlKind::Button, label: "Run", ..Control::default() },
    ];
    host.register_surface(&surface("surf-query", "Query", SurfacePlace::View, SurfaceContent::Widgets(&query), both))?;
    let tree = NodeSurface { layout: NodeLayout::Tree, ..top() };
    let tree = surface("surf-tree", "Databases", SurfacePlace::NavigationPane, SurfaceContent::Nodes(tree), both);
    host.register_surface(&tree)?;
    let info = [
        Control { kind: ControlKind::Note, label: "What the plugin knows", ..Control::default() },
        Control { id: "info", label: "Info", placeholder: "nothing yet", ..Control::default() },
    ];
    host.register_surface(&surface(
        "surf-info",
        "Info",
        SurfacePlace::PreviewPane,
        SurfaceContent::Widgets(&info),
        both,
    ))?;
    let surfaces = ["surf-tables", "surf-query", "surf-tree", "surf-info"];
    host.register_profile(&Profile {
        id: "surf-level",
        fields: &["surf-rows"],
        commands: &["Refresh", "Properties"],
        surfaces: &surfaces,
        counts: true,
        ..Profile::default()
    })?;
    let results =
        Profile { id: "surf-result-level", commands: &["Refresh", "View(Details)"], counts: true, ..Profile::default() };
    host.register_profile(&results)?;
    Ok(())
}

fn table(id: &str, rows: i64) -> Node {
    Node { label: format!("Table {id}"), ..Node::new("surf-table", id) }.with([Value::Number(rows)])
}

fn database(id: &str) -> Node {
    Node { has_children: true, ..Node::new("surf-db", id) }
}

pub fn children(request: &ChildrenRequest) -> Answer<Children> {
    let nodes = match request.node.chain.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [] => vec![database("db1"), database("db2"), Node::new("surf-results", "results")],
        ["db1"] => vec![table("a", 3), table("b", 40)],
        ["db2"] => vec![table("c", 500)],
        ["results"] => {
            let query = QUERY.lock().map(|q| q.clone()).unwrap_or_default();
            (1..=2)
                .map(|n| Node { label: format!("{query} #{n}"), ..Node::new("surf-table", format!("r{n}")) })
                .collect()
        }
        _ => return Answer::Error("No such database".into()),
    };
    Answer::Now(Children::Nodes(nodes))
}

pub fn describe(request: &DescribeRequest) -> Answer<Description> {
    let profile = match request.node.chain.as_slice() {
        [] => "surf-level",
        [only] if only == "results" => "surf-result-level",
        _ => "",
    };
    Answer::Now(Description { profile: profile.into(), ..Description::default() })
}

/// The node a typed address names: `memsurf://` and the ids below the top, or ids below the shown container.
pub fn resolve(request: &ResolveRequest<'_>) -> Answer<Address> {
    let (mut chain, rest) = match request.text.strip_prefix("memsurf://") {
        Some(rest) => (Vec::new(), rest),
        None => (request.base.chain.clone(), request.text),
    };
    chain.extend(rest.split('/').filter(|p| !p.is_empty()).map(str::to_owned));
    match chain.len() <= 1 {
        true => Answer::Now(Address { root: ROOT.to_owned(), chain }),
        false => Answer::Error("No such database".into()),
    }
}

/// A folder as the log names it: the chain of a node path, else the path.
fn named(host: &Host, path: &str) -> String {
    match host.node_address(path) {
        Some(a) if a.root == ROOT => format!("/{}", a.chain.join("/")),
        Some(a) => format!("{}:/{}", a.root, a.chain.join("/")),
        None => path.to_owned(),
    }
}

/// Takes a surface event; false for other events.
pub fn event(host: &Host, event: &Event<'_>) -> bool {
    match event {
        Event::SurfaceShown { surface, folder, .. } => {
            log(host, &format!("surf shown {surface} {}", named(host, folder)))
        }
        Event::SurfaceHidden { surface } => log(host, &format!("surf hidden {surface}")),
        Event::SurfaceChanged { surface, control, value, .. } => {
            log(host, &format!("surf changed {control} {value}"));
            let error = if value.contains("bad") { "No bad" } else { "" };
            let _ = host.surface_set_error(surface, control, error);
        }
        Event::SurfaceButton { surface, button, .. } => {
            let (sql, limit) = (event.value("sql").unwrap_or(""), event.value("limit").unwrap_or(""));
            log(host, &format!("surf {button} sql={sql} limit={limit}"));
            if let Ok(mut q) = QUERY.lock() {
                sql.clone_into(&mut q);
            }
            let _ = host.surface_set_value("surf-info", "info", &format!("ran {sql}"));
            let _ = host.surface_set_enabled(surface, "run", false);
            let results = Address { root: ROOT.into(), chain: vec!["results".into()] };
            if let Ok(path) = host.node_path(&results) {
                let _ = host.navigate(&path, NavTarget::Current, None);
            }
        }
        Event::SurfaceSelection { surface, paths, focused, .. } => {
            let focused = focused.map(|f| named(host, f)).unwrap_or_default();
            log(host, &format!("surf selection {surface} {} {focused}", paths.len()));
        }
        _ => return false,
    }
    true
}

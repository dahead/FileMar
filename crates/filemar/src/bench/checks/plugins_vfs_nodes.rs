//! The plugins self-test's part for 26.5 with the fixture's root `memdb://`, whose nodes are no files: node types
//! and fields of the plugin's own. The Type column shows what the plugin calls each node; a number, a size and a
//! time are shown by the kind of their field and an absent value as an empty cell; a container names the profile
//! of its children, whose first show is sorted by a field of numbers. The nodes are grouped and filtered by a
//! field's values and sorted and grouped by the names of their types.

use super::super::check::{Env, StepFn, frames};
use super::plugins::State;
use super::plugins_vfs_list::{go, level, names, until, vfs};
use crate::commands::Cmd;
use filemar_core::chain;
use filemar_core::listing::filter::{MarkFilter, MarkValue, QuickFilter};
use filemar_core::listing::group::GroupBy;
use filemar_core::listing::sort::{SortKey, SortOrder};
use std::path::PathBuf;
use std::time::Duration;

fn at(chain: &[&str]) -> PathBuf {
    PathBuf::from(chain::path("vfs", "db", chain))
}

pub fn steps(v: &mut Vec<StepFn<State>>) {
    go(v, at(&[]));
    v.push(vfs(|_, e| {
        let level = level(e);
        let ok = level.columns == ["name", "type", "plugin.vfs.rows", "plugin.vfs.owner"];
        e.check("A root of the plugin's own node types shows its fields", ok, level.columns.join(", "));
        let mut types: Vec<&str> = level.nodes.iter().map(|n| n.type_label.as_str()).collect();
        types.sort_unstable();
        let ok = types == ["Table", "Table", "Table", "View"];
        e.check("The Type column names a node as its plugin does", ok, types.join(", "));
        let cells = |name: &str| level.node(name).map(|n| n.cells.clone()).unwrap_or_default();
        let (log, orders) = (cells("log"), cells("orders"));
        e.check("A number is shown with digit grouping", log == ["1,000", "sys"], log.join(" | "));
        e.check("A node without a text has an empty cell", orders == ["12", ""], orders.join(" | "));
    }));
    ordered(v);
    v.push(vfs(|_, e| {
        e.select(&["users"]);
        e.run(Cmd::Open);
    }));
    v.push(until(Duration::from_secs(10), |_, e| e.active_path() == at(&["users"]) && e.list_loaded()));
    v.push(frames(2));
    v.push(vfs(|_, e| {
        let (names, level) = (names(e), level(e));
        let ok = level.columns == ["name", "plugin.vfs.amount", "plugin.vfs.when"];
        e.check("A container of any node type is entered and names its profile", ok, level.columns.join(", "));
        e.check("A profile sorts by a field of numbers", names == ["r2", "r3", "r1"], names.join(", "));
        let cells = |name: &str| level.node(name).map(|n| n.cells.clone()).unwrap_or_default();
        let (r1, r2) = (cells("r1"), cells("r2"));
        let ok =
            r2 == ["2 KB", ""] && r1.first().is_some_and(|a| a == "1 KB") && r1.get(1).is_some_and(|w| !w.is_empty());
        e.check("A size and a time of any node are shown by their field's kind", ok, format!("{r1:?} {r2:?}"));
        let types: Vec<&str> = level.nodes.iter().map(|n| n.type_label.as_str()).collect();
        e.check("Nodes that are no containers are not entered", types == ["Row"; 3], types.join(", "));
    }));
}

/// The field "Owner" of the fixture's top level, as the settings name its column.
const OWNER: &str = "plugin.vfs.owner";

/// Does `f` with the active list.
fn list(e: &mut Env, f: impl FnOnce(&mut crate::list::FileList, &mut gpui::Context<crate::list::FileList>)) {
    e.root(|r, _, cx| r.active_list().map(|l| l.update(cx, f)));
}

/// The groups of the active list (name and number of rows) and the names it shows, in order.
fn groups(e: &Env) -> (Vec<(String, u32)>, Vec<String>) {
    (e.read(|r, cx| r.active_list().map(|l| l.read(cx).bench_groups()).unwrap_or_default()), names(e))
}

/// The top level grouped and filtered by the field "Owner", then sorted and grouped by Type.
fn ordered(v: &mut Vec<StepFn<State>>) {
    // The root's profile names no sort: the list is sorted as the level shown before was.
    v.push(vfs(|_, e| {
        list(e, |l, cx| {
            l.set_plugin_sort(None, false, cx);
            l.set_sort(SortOrder::default(), cx);
            l.set_own_grouping(GroupBy::None, OWNER.into(), cx);
        });
    }));
    v.push(frames(3));
    v.push(vfs(|_, e| {
        let (groups, names) = groups(e);
        let wanted = [("ada", 1), ("sys", 2), ("Unspecified", 1)].map(|(name, rows)| (name.to_owned(), rows));
        let ok = groups == wanted && names == ["users", "audit", "log", "orders"];
        e.check("Nodes are grouped by the values of a field", ok, format!("{groups:?} {names:?}"));
        let choices = e.read(|r, cx| {
            let values = r.active_list().map(|l| l.read(cx).plugin_column_values("vfs", "owner")).unwrap_or_default();
            values.iter().map(|v| (v.label.to_string(), v.count)).collect::<Vec<_>>()
        });
        let ok = choices == [("ada".to_owned(), 1), ("sys".to_owned(), 2)];
        e.check("A field's filter chip lists the values the nodes have", ok, format!("{choices:?}"));
        let filter = MarkFilter {
            column: OWNER.into(),
            plugin: "vfs".into(),
            value: MarkValue::Cell { column: "owner".into(), text: "sys".into() },
            label: "sys".into(),
        };
        list(e, |l, cx| l.set_quick(QuickFilter { marks: vec![filter], ..QuickFilter::default() }, cx));
    }));
    v.push(frames(2));
    v.push(vfs(|_, e| {
        let names = names(e);
        e.check(
            "A field's filter chip keeps the nodes with the chosen value",
            names == ["audit", "log"],
            names.join(", "),
        );
        list(e, |l, cx| {
            l.set_quick(QuickFilter::default(), cx);
            l.set_own_grouping(GroupBy::Type, String::new(), cx);
            l.set_sort(SortOrder { key: SortKey::Type, descending: false }, cx);
        });
    }));
    v.push(frames(3));
    v.push(vfs(|_, e| {
        let (groups, names) = groups(e);
        let wanted = [("Table", 3), ("View", 1)].map(|(name, rows)| (name.to_owned(), rows));
        e.check("Nodes are grouped by the names of their types", groups == wanted, format!("{groups:?}"));
        let ok = names == ["log", "orders", "users", "audit"];
        e.check("Sorting by Type goes by the names of the nodes' types", ok, names.join(", "));
        list(e, |l, cx| l.set_own_grouping(GroupBy::None, String::new(), cx));
    }));
    v.push(frames(3));
    v.push(vfs(|_, e| {
        let names = names(e);
        let ok = names == ["log", "orders", "users", "audit"];
        e.check("The order by Type holds without groups", ok, names.join(", "));
        list(e, |l, cx| {
            l.set_sort(SortOrder::default(), cx);
            l.end_own_grouping(cx);
        });
    }));
    v.push(frames(2));
}

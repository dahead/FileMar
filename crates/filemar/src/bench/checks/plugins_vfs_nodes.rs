//! The plugins self-test's part for 26.5 with the fixture's root `memdb://`, whose nodes are no files: node types
//! and fields of the plugin's own. The Type column shows what the plugin calls each node; a number, a size and a
//! time are shown by the kind of their field and an absent value as an empty cell; a container names the profile
//! of its children, whose first show is sorted by a field of numbers.

use super::super::check::{StepFn, frames};
use super::plugins::State;
use super::plugins_vfs_list::{go, level, names, until, vfs};
use crate::commands::Cmd;
use filemar_core::chain;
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
        let types: Vec<&str> = level.nodes.iter().map(|n| n.type_label.as_str()).collect();
        e.check("The Type column names a node as its plugin does", types == ["Table"; 3], types.join(", "));
        let cells = |name: &str| level.node(name).map(|n| n.cells.clone()).unwrap_or_default();
        let (log, orders) = (cells("log"), cells("orders"));
        e.check("A number is shown with digit grouping", log == ["1,000", "sys"], log.join(" | "));
        e.check("A node without a text has an empty cell", orders == ["12", ""], orders.join(" | "));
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

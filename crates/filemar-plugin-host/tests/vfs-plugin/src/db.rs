//! 26.5: a root whose nodes are no files – `db` with the scheme `memdb` and the separator `.` –, made of node
//! types and fields of the plugin's own:
//!
//! - node types: `database` (the root), `table` and `view` (containers), `row`;
//! - the top (profile `tables`: Type, "Rows" – a number –, "Owner" – a text to group and filter by): the tables
//!   `users` (3 rows, owned by "ada"), `orders` (12 rows, no owner) and `log` (1,000 rows, owned by "sys"), and
//!   the view `audit` (owned by "sys");
//! - a table (profile `row-list`: "Amount" – a size –, "When" – a time; sorted by Amount, descending): three rows
//!   `r1` … `r3` with amounts of 5, 2,048 and 300 bytes; `r2` has no time.

use filemar_plugin_api::{
    Answer, Children, ChildrenRequest, DescribeRequest, Description, Error, Field, FieldKind, Host, Node, NodeType,
    Profile, Root, Value,
};

pub const ROOT: &str = "db";

pub fn register(host: &Host) -> Result<(), Error> {
    host.register_node_type(&NodeType { id: "database", label: "Database", container: true, ..NodeType::default() })?;
    host.register_node_type(&NodeType { id: "table", label: "Table", container: true, ..NodeType::default() })?;
    host.register_node_type(&NodeType { id: "view", label: "View", container: true, ..NodeType::default() })?;
    host.register_node_type(&NodeType { id: "row", label: "Row", ..NodeType::default() })?;
    let field = |id, title, kind| Field { id, title, kind, sort: true, ..Field::default() };
    host.register_field(&field("rows", "Rows", FieldKind::Number))?;
    host.register_field(&Field { group: true, filter: true, ..field("owner", "Owner", FieldKind::Text) })?;
    host.register_field(&field("amount", "Amount", FieldKind::Size))?;
    host.register_field(&field("when", "When", FieldKind::Time))?;
    host.register_profile(&Profile {
        id: "tables",
        fields: &["rows", "owner"],
        type_column: true,
        commands: filemar_plugin_api::files::COMMANDS,
        counts: true,
        ..Profile::default()
    })?;
    host.register_profile(&Profile {
        id: "row-list",
        fields: &["amount", "when"],
        sort: "amount",
        descending: true,
        commands: filemar_plugin_api::files::COMMANDS,
        counts: true,
        ..Profile::default()
    })?;
    host.register_root(&Root {
        id: ROOT,
        title: "Database",
        scheme: "memdb",
        separator: ".",
        node_type: "database",
        profile: "tables",
        ..Root::default()
    })
}

pub fn children(request: &ChildrenRequest) -> Answer<Children> {
    let table = |id: &str, rows: i64, owner: &str| {
        let owner = if owner.is_empty() { Value::None } else { owner.into() };
        Node { has_children: true, ..Node::new("table", id).with([rows.into(), owner]) }
    };
    let row = |id: &str, amount: i64, when: Option<i64>| {
        Node::new("row", id).with([amount.into(), when.map_or(Value::None, Value::Number)])
    };
    Answer::Now(Children::Nodes(match request.node.chain.as_slice() {
        [] => vec![
            table("users", 3, "ada"),
            table("orders", 12, ""),
            table("log", 1000, "sys"),
            Node::new("view", "audit").with([Value::None, "sys".into()]),
        ],
        [_table] => vec![row("r1", 5, Some(1_700_000_000)), row("r2", 2048, None), row("r3", 300, Some(1_600_000_000))],
        _ => return Answer::Error("No such table".into()),
    }))
}

pub fn describe(request: &DescribeRequest) -> Answer<Description> {
    let profile = if request.node.chain.len() == 1 { "row-list" } else { "" };
    Answer::Now(Description { profile: profile.into(), ..Description::default() })
}

//! What a node has, in words: its label, the label of its type, its address and its values, each under the title
//! of its field. The Properties dialog shows these rows as a node's General page, and the tooltip of a node in a
//! list shows the same.

use crate::list::format;
use filemar_core::i18n::t;
use filemar_core::{chain, virtual_folder};
use filemar_plugin_api::abi::{FIELD_CHANGED, FIELD_CREATED, FIELD_LENGTH, FIELD_SIZE, FIELD_TIME};
use filemar_plugin_host::client::Value;
use std::path::{Path, PathBuf};

/// Formats a node's value by the kind of its field (`FIELD_TEXT` … `FIELD_CREATED`): a size like a file's, a time
/// like a file's date, a number with the digit grouping of the UI language; nothing for no value.
pub fn value_text(value: Value<'_>, kind: u32, out: &mut String) {
    out.clear();
    match (value, kind) {
        (Value::None, _) => {}
        (Value::Text(text), _) => out.push_str(text),
        (Value::Number(bytes), FIELD_SIZE | FIELD_LENGTH) => format::size_kb(u64::try_from(bytes).unwrap_or(0), out),
        (Value::Number(seconds), FIELD_TIME | FIELD_CHANGED | FIELD_CREATED) => format::date(seconds, out),
        (Value::Number(number), _) => {
            if number < 0 {
                out.push('-');
            }
            format::thousands(number.unsigned_abs(), out);
        }
    }
}

/// A node as a list or its plugin states it.
pub struct Node<'a> {
    /// The id of its plugin.
    pub plugin: &'a str,
    pub label: &'a str,
    /// The id of its node type.
    pub node_type: &'a str,
    /// Its address as the address bar would show it; empty: none known.
    pub address: &'a str,
    /// The ids of the fields its values follow (its container's profile).
    pub fields: &'a [String],
}

/// The rows of `node`: (title, text) for its label, its type, its address and each value it has (`value`: the
/// one for a field's index).
pub fn rows<'v>(node: &Node, value: impl Fn(usize) -> Value<'v>) -> Vec<(String, String)> {
    let mut rows = vec![(t("Name").to_owned(), node.label.to_owned())];
    let type_label = super::types::get(node.plugin, node.node_type).map(|t| t.label.clone());
    if let Some(label) = type_label.filter(|l| !l.is_empty()) {
        rows.push((t("Type").to_owned(), label));
    }
    if !node.address.is_empty() {
        rows.push((t("Address").to_owned(), node.address.to_owned()));
    }
    let mut text = String::new();
    for (index, id) in node.fields.iter().enumerate() {
        let Some((kind, title)) = super::types::field(node.plugin, id) else { continue };
        value_text(value(index), kind, &mut text);
        if !text.is_empty() {
            rows.push((title, std::mem::take(&mut text)));
        }
    }
    rows
}

/// The rows as a tooltip: the label, then a line "title: text" per further row.
pub fn tooltip(rows: &[(String, String)]) -> String {
    let mut lines = rows.iter();
    let mut out = lines.next().map(|(_, label)| label.clone()).unwrap_or_default();
    for (title, text) in lines {
        out.push('\n');
        out.push_str(title);
        out.push_str(": ");
        out.push_str(text);
    }
    out
}

/// The container of the node `path`; `None` for a root.
pub fn container(path: &Path) -> Option<PathBuf> {
    let level = virtual_folder::vfs_level(path)?;
    chain::parent(path.to_str()?, level.argument).map(PathBuf::from)
}

/// The ids of the fields the values of the node `path` follow: those of its container's profile.
pub fn fields_of(path: &Path) -> Vec<String> {
    let profile = container(path).and_then(|container| super::profiles::of_level(&container));
    profile.map(|p| p.fields.clone()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use filemar_plugin_host::client::NodeType;

    #[test]
    fn a_node_shows_its_label_type_address_and_the_values_it_has_under_their_titles() {
        super::super::types::set(
            "facts-test",
            NodeType { id: "table".into(), label: "Table".into(), ..NodeType::default() },
        );
        super::super::types::set_field("facts-test", "rows", filemar_plugin_api::abi::FIELD_NUMBER, "Rows");
        super::super::types::set_field("facts-test", "owner", filemar_plugin_api::abi::FIELD_TEXT, "Owner");
        let fields = ["rows".to_owned(), "owner".to_owned(), "unknown".to_owned()];
        let node =
            Node { plugin: "facts-test", label: "users", node_type: "table", address: "db://users", fields: &fields };
        let shown = rows(&node, |field| if field == 0 { Value::Number(3) } else { Value::None });
        let pairs: Vec<(&str, &str)> = shown.iter().map(|(title, text)| (title.as_str(), text.as_str())).collect();
        assert_eq!(pairs, [("Name", "users"), ("Type", "Table"), ("Address", "db://users"), ("Rows", "3")]);
        assert_eq!(tooltip(&shown), "users\nType: Table\nAddress: db://users\nRows: 3");
        super::super::types::remove("facts-test", None);
        let path = filemar_core::chain::path("facts-test", "db", &["users", "r1"]);
        assert_eq!(
            container(Path::new(&path)),
            Some(PathBuf::from(filemar_core::chain::path("facts-test", "db", &["users"])))
        );
        assert_eq!(container(Path::new(&filemar_core::chain::path::<&str>("facts-test", "db", &[]))), None);
    }
}

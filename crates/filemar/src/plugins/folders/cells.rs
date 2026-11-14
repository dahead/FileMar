//! Per-item cell texts of the plugins' columns (API 0.5) and the value an item has in a plugin column: its cell
//! text there, else its marks there. Sorting, grouping and the quick filter chips work on these values; a cell text
//! takes precedence over the marks' texts in its column.

use super::{FolderMarks, Marks, PluginFolder};
use crate::plugins::view::PluginMark;
use filemar_core::listing::filter::MarkValue;
use filemar_core::listing::sort::natural_cmp;
use filemar_plugin_host::client::Cell;
use gpui::{Rgba, SharedString};
use std::collections::HashMap;
use std::sync::Arc;

/// Column id → item name → cell text. The texts of a column are shared with the data that replaced another part
/// of the folder's.
pub(super) type Cells = HashMap<String, Arc<HashMap<String, SharedString>>>;

/// The cells of a folder data message by column (a later cell of the same item and column wins). Equal texts share
/// one string: a column holds few distinct values (an initial, a state, a group) for many items.
pub(super) fn by_column(cells: Vec<Cell>) -> Cells {
    let mut out: HashMap<String, HashMap<String, SharedString>> = HashMap::new();
    let mut shared: HashMap<String, SharedString> = HashMap::new();
    for Cell { name, column, text } in cells {
        let text = match shared.get(&text) {
            Some(s) => s.clone(),
            None => shared.entry(text).or_insert_with_key(|t| SharedString::from(t.clone())).clone(),
        };
        match out.get_mut(&column) {
            Some(items) => items.insert(name, text),
            None => out.entry(column).or_default().insert(name, text),
        };
    }
    out.into_iter().map(|(column, texts)| (column, Arc::new(texts))).collect()
}

/// A distinct value of a plugin column in a folder.
#[derive(Clone, Debug)]
pub enum Value {
    Mark(Arc<PluginMark>),
    Cell(SharedString),
}

/// A value of a plugin column with what groups and filter chips call it and how many items have it.
#[derive(Clone, Debug)]
pub struct ColumnValue {
    pub value: Value,
    pub label: SharedString,
    pub count: usize,
}

impl ColumnValue {
    /// The color a filter chip's menu shows for it (a mark's color; cell texts have none).
    pub fn color(&self, dark: bool) -> Option<Rgba> {
        match &self.value {
            Value::Mark(m) => m.color(dark),
            Value::Cell(_) => None,
        }
    }

    /// What a filter chip keeps for it (`column`: the column's id).
    pub fn filter_value(&self, column: &str) -> MarkValue {
        match &self.value {
            Value::Mark(m) => MarkValue::Mark(m.id.clone()),
            Value::Cell(text) => MarkValue::Cell { column: column.to_owned(), text: text.to_string() },
        }
    }
}

impl PluginFolder {
    fn cell(&self, column: &str, name: &str) -> Option<&SharedString> {
        self.cells.get(column)?.get(name)
    }
}

impl FolderMarks {
    fn plugin(&self, plugin: &str) -> Option<&PluginFolder> {
        self.plugins.iter().find(|p| p.plugin == plugin).map(|p| &**p)
    }

    /// Item `name`'s cell text in `plugin`'s column `column`.
    pub fn cell(&self, plugin: &str, column: &str, name: &str) -> Option<&SharedString> {
        self.plugin(plugin)?.cell(column, name)
    }

    /// What groups call item `name`'s value in the column: its cell text, else the label of its first mark there.
    pub fn item_label(&self, plugin: &str, column: &str, name: &str) -> Option<SharedString> {
        match self.cell(plugin, column, name) {
            Some(text) => Some(text.clone()),
            None => self.marks(plugin, column, name).next().map(PluginMark::sort_label),
        }
    }

    /// The lowercase text item `name` sorts by in the column: its cell text, else its marks' texts joined with
    /// ", "; `None` without either.
    pub fn sort_text(&self, plugin: &str, column: &str, name: &str) -> Option<String> {
        if let Some(text) = self.cell(plugin, column, name) {
            return Some(text.to_lowercase());
        }
        let mut out: Option<String> = None;
        for mark in self.marks(plugin, column, name) {
            let text = out.get_or_insert_with(String::new);
            if !text.is_empty() {
                text.push_str(", ");
            }
            text.push_str(&mark.text.to_lowercase());
        }
        out
    }

    /// Whether item `name` has `value` (a filter chip's choice) of `plugin`.
    pub fn has_value(&self, plugin: &str, value: &MarkValue, name: &str) -> bool {
        match value {
            MarkValue::Mark(mark) => self.has_mark(plugin, mark, name),
            MarkValue::Cell { column, text } => self.cell(plugin, column, name).is_some_and(|t| t.as_ref() == text),
        }
    }

    /// The distinct values of `plugin`'s column `column` in the folder, with the number of items having each, in
    /// the natural order of their labels: every cell text, and the marks of the items without a cell text there.
    pub fn column_values(&self, plugin: &str, column: &str) -> Vec<ColumnValue> {
        let Some(data) = self.plugin(plugin) else { return Vec::new() };
        let cells = data.cells.get(column);
        let mut out: Vec<ColumnValue> = Vec::new();
        if let Some(cells) = cells {
            let mut texts: HashMap<&str, usize> = HashMap::new();
            for text in cells.values() {
                let next = texts.len();
                match texts.entry(text.as_ref()) {
                    std::collections::hash_map::Entry::Occupied(e) => out[*e.get()].count += 1,
                    std::collections::hash_map::Entry::Vacant(e) => {
                        e.insert(next);
                        out.push(ColumnValue { value: Value::Cell(text.clone()), label: text.clone(), count: 1 });
                    }
                }
            }
        }
        let first_mark = out.len();
        let marked = data.items.iter().filter(|(name, _)| cells.is_none_or(|c| !c.contains_key(name.as_str())));
        for mark in marked.flat_map(|(_, m)| Marks::all(m)).filter(|m| m.column == column) {
            let known =
                out[first_mark..].iter_mut().find(|v| matches!(&v.value, Value::Mark(m) if Arc::ptr_eq(m, mark)));
            match known {
                Some(v) => v.count += 1,
                None => out.push(ColumnValue { value: Value::Mark(mark.clone()), label: mark.sort_label(), count: 1 }),
            }
        }
        let mut keyed: Vec<(String, ColumnValue)> = out.into_iter().map(|v| (v.label.to_lowercase(), v)).collect();
        keyed.sort_by(|a, b| natural_cmp(&a.0, &b.0));
        keyed.into_iter().map(|(_, v)| v).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::FolderCache;
    use crate::plugins::view::ViewContributions;
    use filemar_core::listing::filter::MarkValue;
    use filemar_plugin_host::client::{Cell, FolderData, Mark};
    use std::path::Path;

    fn cell(name: &str, column: &str, text: &str) -> Cell {
        Cell { name: name.into(), column: column.into(), text: text.into() }
    }

    fn folder() -> std::sync::Arc<super::FolderMarks> {
        let mut view = ViewContributions::default();
        let tint = filemar_plugin_api::abi::MARK_TINT_ROW;
        let mark = Mark {
            id: "m".into(),
            column: "c".into(),
            text: "Mark".into(),
            color: 0xFF00_FF00,
            flags: tint,
            ..Mark::default()
        };
        view.add_mark("p", mark);
        let data = FolderData {
            folder: "/w".into(),
            marks: vec![("a".into(), "m".into()), ("b".into(), "m".into()), ("c".into(), "m".into())],
            status: String::new(),
            cells: vec![
                cell("a", "c", "hash 10"),
                cell("b", "c", "hash 9"),
                cell("d", "c", "hash 10"),
                cell("d", "x", "y"),
            ],
        };
        let mut cache = FolderCache::default();
        cache.set("p", data, &view);
        cache.get(Path::new("/w")).unwrap()
    }

    #[test]
    fn a_cell_text_takes_precedence_over_marks() {
        let marks = folder();
        assert_eq!(marks.cell("p", "c", "a").map(|s| s.as_ref()), Some("hash 10"));
        assert_eq!(marks.item_label("p", "c", "a").as_deref(), Some("hash 10"));
        assert_eq!(marks.item_label("p", "c", "c").as_deref(), Some("Mark"), "no cell: the mark's label");
        assert_eq!(marks.sort_text("p", "c", "b").as_deref(), Some("hash 9"));
        assert_eq!(marks.sort_text("p", "c", "c").as_deref(), Some("mark"));
        assert!(marks.cell("p", "x", "a").is_none() && marks.item_label("q", "c", "a").is_none());
    }

    #[test]
    fn column_values_count_cells_and_the_marks_of_items_without_one() {
        let marks = folder();
        let values: Vec<(String, usize)> =
            marks.column_values("p", "c").iter().map(|v| (v.label.to_string(), v.count)).collect();
        let expected = [("hash 9", 1), ("hash 10", 2), ("Mark", 1)].map(|(l, n)| (l.to_owned(), n));
        assert_eq!(values, expected, "natural order; only item c counts for the mark");
        let cell = MarkValue::Cell { column: "c".into(), text: "hash 10".into() };
        assert!(marks.has_value("p", &cell, "d") && !marks.has_value("p", &cell, "b"));
        assert!(marks.has_value("p", &MarkValue::Mark("m".into()), "a"));
    }

    #[test]
    fn marks_tint_rows() {
        let marks = folder();
        assert!(marks.has_tints());
        assert_eq!(marks.row_tint("a", false), Some(gpui::rgb(0x00FF00)));
        assert!(marks.row_tint("d", false).is_none());
    }
}

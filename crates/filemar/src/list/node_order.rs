//! Ordering the nodes of a plugin's container (API 0.9) by what they carry: groups and quick filter chips by a
//! field – a group or a choice per distinct shown value –, and sorting and grouping by the names of their types.
//! The values are read once per change of the order, never per row while painting.

use super::FileList;
use super::plugin_order::ColumnRef;
use crate::plugins::folders::{ColumnValue, Value as ColumnText};
use filemar_core::i18n::t;
use filemar_core::listing::custom;
use filemar_core::listing::group::{self, GroupBy, GroupHead, GroupLabel};
use filemar_core::listing::sort::{SortKey, natural_cmp};
use filemar_plugin_host::client::Value;
use gpui::SharedString;
use std::cmp::Ordering;
use std::collections::HashMap;

/// The rank of an item without a value.
pub(super) const NO_VALUE: u32 = u32::MAX;

/// The distinct values of a field among nodes, as their cells show them.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Ranked {
    /// Per item, the index of its value in `labels`; [`NO_VALUE`]: it has none.
    pub ranks: Vec<u32>,
    /// What the cells show, in display order: numbers, sizes and times by their value, then texts in natural
    /// order.
    pub labels: Vec<SharedString>,
    /// The number of items per label.
    pub counts: Vec<usize>,
}

/// Ranks the values `items` (item index, value) of a field of `kind` among `len` items. Values whose cells show
/// the same text are one: no item is formatted, only each distinct value.
pub(super) fn rank<'a>(len: usize, items: impl Iterator<Item = (usize, Value<'a>)>, kind: u32) -> Ranked {
    let (mut texts, mut numbers): (HashMap<&str, u32>, HashMap<i64, u32>) = Default::default();
    let mut distinct: Vec<(Value<'a>, usize)> = Vec::new();
    let mut ranks = vec![NO_VALUE; len];
    for (i, value) in items {
        let mut new = || {
            distinct.push((value, 0));
            distinct.len() as u32 - 1
        };
        let id = match value {
            Value::None | Value::Text("") => continue,
            Value::Text(text) => *texts.entry(text).or_insert_with(&mut new),
            Value::Number(number) => *numbers.entry(number).or_insert_with(&mut new),
        };
        distinct[id as usize].1 += 1;
        if let Some(rank) = ranks.get_mut(i) {
            *rank = id;
        }
    }
    // Distinct values with the same text in their cells (two times of one minute) are one label.
    let mut by_label: HashMap<String, usize> = HashMap::with_capacity(distinct.len());
    let mut merged: Vec<(String, Value<'a>, usize)> = Vec::with_capacity(distinct.len());
    let mut text = String::new();
    let label_of: Vec<usize> = distinct
        .iter()
        .map(|&(value, count)| {
            crate::plugins::vfs::facts::value_text(value, kind, &mut text);
            let at = *by_label.entry(text.clone()).or_insert(merged.len());
            match merged.get_mut(at) {
                Some(known) => known.2 += count,
                None => merged.push((text.clone(), value, count)),
            }
            at
        })
        .collect();
    let mut order: Vec<usize> = (0..merged.len()).collect();
    order.sort_by(|&a, &b| match (merged[a].1, merged[b].1) {
        (Value::Number(a), Value::Number(b)) => a.cmp(&b),
        (Value::Number(_), _) => Ordering::Less,
        (_, Value::Number(_)) => Ordering::Greater,
        _ => natural_cmp(&merged[a].0, &merged[b].0),
    });
    let mut position = vec![0; merged.len()];
    for (at, &label) in order.iter().enumerate() {
        position[label] = at as u32;
    }
    for rank in ranks.iter_mut().filter(|rank| **rank != NO_VALUE) {
        *rank = position[label_of[*rank as usize]];
    }
    let counts = order.iter().map(|&label| merged[label].2).collect();
    let labels = order.iter().map(|&label| SharedString::from(std::mem::take(&mut merged[label].0))).collect();
    Ranked { ranks, labels, counts }
}

impl FileList {
    /// Where the values of `plugin`'s field `field` stand in the shown nodes' values; `None` unless children of
    /// one of the plugin's containers are shown with a profile that lists the field.
    pub(super) fn field_index(&self, plugin: &str, field: &str) -> Option<usize> {
        filemar_core::virtual_folder::vfs_level(&self.folder).filter(|l| l.plugin == plugin)?;
        self.level.head.fields.iter().position(|id| id == field)
    }

    /// Whether the shown nodes carry values of `plugin`'s field `field`.
    pub fn shows_field(&self, plugin: &str, field: &str) -> bool {
        self.field_index(plugin, field).is_some()
    }

    /// The distinct values of the field among the shown container's nodes; `None` where [`Self::field_index`] is.
    pub(super) fn field_ranks(&self, plugin: &str, field: &str) -> Option<Ranked> {
        let index = self.field_index(plugin, field)?;
        let kind = crate::plugins::vfs::types::field_kind(plugin, field).unwrap_or_default();
        let entries = &self.level.entries;
        Some(rank(self.listing.len(), (0..entries.len()).map(|i| (i, entries.value(i, index))), kind))
    }

    /// The choices of a field's quick filter chip: the values the shown container's nodes have, with their counts.
    pub(super) fn field_values(&self, plugin: &str, field: &str) -> Option<Vec<ColumnValue>> {
        let ranked = self.field_ranks(plugin, field)?;
        let value = |(label, count): (SharedString, usize)| ColumnValue {
            value: ColumnText::Cell(label.clone()),
            label,
            count,
        };
        Some(ranked.labels.into_iter().zip(ranked.counts).map(value).collect())
    }

    /// Groups the view by the values of a field, a group per distinct shown value and one for the nodes without;
    /// `None` when `col` is no field of the shown container.
    pub(super) fn field_groups(&mut self, col: &ColumnRef) -> Option<Vec<GroupHead>> {
        let ranked = self.field_ranks(&col.plugin, &col.column)?;
        let none = ranked.labels.len() as u32;
        let heads = group::group_with(&mut self.view, |i| {
            let rank = ranked.ranks.get(i as usize).copied().filter(|&rank| rank != NO_VALUE).unwrap_or(none);
            (rank, GroupLabel::Custom(rank))
        });
        let mut labels = ranked.labels;
        labels.push(t("Unspecified").into());
        self.plugins.order.group_labels = labels;
        Some(heads)
    }

    /// The names of the node types of the shown nodes, lowercase, by their index in the nodes' type table.
    fn type_keys(&self) -> Vec<String> {
        self.level.types.iter().map(|shown| shown.label.to_lowercase()).collect()
    }

    /// The index of the type of node `i` in the nodes' type table.
    fn type_of(&self, i: u32) -> Option<usize> {
        self.level.entries.nodes.get(i as usize).map(|node| usize::from(node.node_type))
    }

    /// Sorts `order` by the names of the nodes' types where a plugin's container is sorted by Type; true when it
    /// did.
    pub(super) fn sort_by_node_type(&mut self) -> bool {
        if self.sort.key != SortKey::Type || !self.in_vfs_level() {
            return false;
        }
        let keys = self.type_keys();
        let mut order = std::mem::take(&mut self.order);
        let key = |i: u32| self.type_of(i).and_then(|at| keys.get(at)).map(String::as_str).filter(|k| !k.is_empty());
        custom::sort_by_text(&self.listing, &mut order, key, self.sort.descending);
        self.order = order;
        true
    }

    /// Groups the view by the names of the nodes' types where a plugin's container is grouped by Type; `None`
    /// elsewhere.
    pub(super) fn node_type_groups(&mut self) -> Option<Vec<GroupHead>> {
        if self.group_by != GroupBy::Type || !self.in_vfs_level() {
            return None;
        }
        // Types with the same name form one group.
        let keys = self.type_keys();
        let mut names: Vec<&str> = keys.iter().map(String::as_str).collect();
        names.sort_by(|a, b| natural_cmp(a, b));
        names.dedup();
        let rank_of: Vec<u32> =
            keys.iter().map(|key| names.iter().position(|name| name == key).unwrap_or_default() as u32).collect();
        let mut labels = vec![SharedString::default(); names.len()];
        for (shown, &rank) in self.level.types.iter().zip(&rank_of) {
            labels[rank as usize] = shown.label.clone().into();
        }
        let none = labels.len() as u32;
        let mut view = std::mem::take(&mut self.view);
        let heads = group::group_with(&mut view, |i| {
            let rank = self.type_of(i).and_then(|at| rank_of.get(at)).copied().unwrap_or(none);
            (rank, GroupLabel::Custom(rank))
        });
        self.view = view;
        labels.push(t("Unspecified").into());
        self.plugins.order.group_labels = labels;
        Some(heads)
    }
}

impl FileList {
    /// The groups of the view as the self-test checks them: each group's name and number of rows.
    pub fn bench_groups(&self) -> Vec<(String, u32)> {
        let name = |head: &GroupHead| {
            let mut name = String::new();
            self.push_group_label(head.label, |_| None, &mut name);
            (name, head.rows)
        };
        self.groups.iter().map(name).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use filemar_plugin_api::abi::{FIELD_NUMBER, FIELD_TEXT};

    #[test]
    fn texts_are_ranked_in_natural_order_and_items_without_a_value_have_no_rank() {
        let values = ["b 10", "", "b 9", "a", "b 10"].map(Value::Text);
        let ranked = rank(6, values.into_iter().enumerate(), FIELD_TEXT);
        assert_eq!(ranked.labels, ["a", "b 9", "b 10"].map(SharedString::from));
        assert_eq!(ranked.ranks, [2, NO_VALUE, 1, 0, 2, NO_VALUE]);
        assert_eq!(ranked.counts, [1, 1, 2]);
    }

    #[test]
    fn numbers_are_ranked_by_their_value_before_texts() {
        let values = [Value::Number(1200), Value::Text("n/a"), Value::Number(7), Value::None, Value::Number(1200)];
        let ranked = rank(5, values.into_iter().enumerate(), FIELD_NUMBER);
        assert_eq!(ranked.ranks, [1, 2, 0, NO_VALUE, 1]);
        assert_eq!((ranked.labels.len(), ranked.labels[0].as_ref(), ranked.labels[2].as_ref()), (3, "7", "n/a"));
        assert_eq!(ranked.counts, [1, 2, 1]);
    }
}

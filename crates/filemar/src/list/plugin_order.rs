//! Sorting, grouping and filtering by plugins' columns (API 0.4): the values are the items' cell texts (API 0.5),
//! else the texts of their marks, in the plugins' folder data ([`crate::plugins::folders`]), read once per change –
//! never per row while painting. In a plugin's container (API 0.9) the values of a field are the nodes' own.
//! The columns are named by their settings key (`plugin.<plugin id>.<column id>`); [`FileList::sync_plugins`]
//! resolves the keys at the start of a paint and orders the list again when the folder data changed.

use super::FileList;
use crate::plugins::folders::ColumnValue;
use crate::plugins::view::ViewContributions;
use filemar_core::i18n::t;
use filemar_core::listing::custom;
use filemar_core::listing::group::{self, GroupHead, GroupLabel};
use gpui::{Context, SharedString};
use std::borrow::Cow;
use std::collections::HashMap;

/// A plugin column resolved from its key: plugin id and column id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::list) struct ColumnRef {
    pub plugin: String,
    pub column: String,
}

/// What the list orders by from plugins, resolved at the start of a paint.
#[derive(Default)]
pub(super) struct PluginOrder {
    pub sort: Option<ColumnRef>,
    pub group: Option<ColumnRef>,
    /// The labels of the groups of the last grouping (`GroupLabel::Custom` indexes them).
    pub group_labels: Vec<SharedString>,
    /// Sort, group or filter changed: resolve and order again at the next paint.
    pub dirty: bool,
}

fn resolve(
    view: &ViewContributions,
    key: &str,
    wanted: impl Fn(&crate::plugins::view::PluginColumn) -> bool,
) -> Option<ColumnRef> {
    view.column(key).filter(|c| wanted(c)).map(|c| ColumnRef { plugin: c.plugin.clone(), column: c.id.clone() })
}

/// [`FileList::plugin_key`] from the list's parts (for callers that borrow other fields of the list meanwhile).
pub(super) fn key_of<'a>(
    listing: &'a filemar_core::listing::Listing,
    level: &'a super::level::Level,
    in_plugin_folder: bool,
    item: u32,
) -> Cow<'a, str> {
    let i = item as usize;
    if !in_plugin_folder || i >= level.entries.len() {
        return Cow::Borrowed(listing.name(i));
    }
    // In a virtual folder an item is named by its real path. An entry of a virtual file system without one is
    // named by its address, kept as what follows its level there: for most entries that is their id as it is.
    let (entries, real) = (&level.entries, level.real_path(i));
    if !real.is_empty() {
        return Cow::Borrowed(real);
    }
    let id = entries.id(i);
    if !entries.has_chain(i) && filemar_core::chain::is_plain(id) {
        return Cow::Borrowed(id);
    }
    let mut rest = String::new();
    for segment in entries.chain(i).chain([id]) {
        filemar_core::chain::push(&mut rest, segment);
    }
    rest.remove(0);
    Cow::Owned(rest)
}

impl FileList {
    /// The plugin column (settings key) the list is sorted by; `None`: a built-in sort key.
    pub fn plugin_sort(&self) -> Option<&str> {
        self.plugin_sort.as_deref()
    }

    /// Sorts by plugin column `key` (`None`: back to the built-in key of [`Self::sort`]); `descending` sets the
    /// direction.
    pub fn set_plugin_sort(&mut self, key: Option<String>, descending: bool, cx: &mut Context<Self>) {
        self.plugin_sort = key;
        self.sort.descending = descending;
        self.plugins.order.dirty = true;
        self.resort();
        cx.notify();
    }

    /// A click on the header of a sortable plugin column: the same column toggles the direction, another starts
    /// ascending.
    pub(super) fn click_plugin_sort(&mut self, key: &str, cx: &mut Context<Self>) {
        let descending = self.plugin_sort.as_deref() == Some(key) && !self.sort.descending;
        self.set_plugin_sort(Some(key.to_owned()), descending, cx);
    }

    /// The built-in order was chosen (menu, header): plugin sorting ends.
    pub(super) fn end_plugin_sort(&mut self) {
        if self.plugin_sort.take().is_some() {
            self.plugins.order.sort = None;
        }
    }

    /// Resolves the plugin sort and group columns against the running plugins (start of a paint); true when the
    /// list must be ordered again.
    pub(super) fn resolve_plugin_order(&mut self, view: &ViewContributions, group_key: &str) -> bool {
        let order = &mut self.plugins.order;
        let sort = self.plugin_sort.as_deref().and_then(|k| resolve(view, k, |c| c.sort));
        let group = (!group_key.is_empty()).then(|| resolve(view, group_key, |c| c.group)).flatten();
        let changed = order.sort != sort || order.group != group || std::mem::take(&mut order.dirty);
        (order.sort, order.group) = (sort, group);
        changed
    }

    /// Whether anything of the list's order comes from plugins (their data changing means ordering again).
    pub(super) fn ordered_by_plugins(&self) -> bool {
        self.plugins.order.sort.is_some() || self.plugins.order.group.is_some() || !self.find.quick.marks.is_empty()
    }

    /// What plugins name item `item` by in their folder data: its name, in a plugin's virtual folder its path.
    pub(super) fn plugin_key(&self, item: u32) -> Cow<'_, str> {
        key_of(&self.listing, &self.level, self.in_plugin_folder(), item)
    }

    /// Sorts `order` by the plugin column, if the list is sorted by one; true when it did.
    pub(super) fn sort_by_plugin(&mut self) -> bool {
        let Some(col) = self.plugins.order.sort.clone() else { return false };
        use filemar_plugin_host::client::Value;
        let items = 0..self.listing.len() as u32;
        let mut order = std::mem::take(&mut self.order);
        // Nodes carry their values: numbers, sizes and times are compared as numbers.
        let numbers = self.in_vfs_level()
            && items
                .clone()
                .any(|i| matches!(self.node_value(&col.plugin, &col.column, i as usize), Some(Value::Number(_))));
        if numbers {
            let keys: Vec<Option<i64>> = items
                .map(|i| match self.node_value(&col.plugin, &col.column, i as usize) {
                    Some(Value::Number(number)) => Some(number),
                    _ => None,
                })
                .collect();
            custom::sort_by_number(&self.listing, &mut order, |i| keys[i as usize], self.sort.descending);
        } else {
            let marks = self.plugins.marks.clone().unwrap_or_default();
            let keys: Vec<Option<String>> = items
                .map(|i| match self.node_value(&col.plugin, &col.column, i as usize) {
                    Some(Value::Text(text)) => (!text.is_empty()).then(|| text.to_lowercase()),
                    Some(_) => None,
                    None => marks.sort_text(&col.plugin, &col.column, &self.plugin_key(i)),
                })
                .collect();
            custom::sort_by_text(&self.listing, &mut order, |i| keys[i as usize].as_deref(), self.sort.descending);
        }
        self.order = order;
        true
    }

    /// Drops the shown items that lack a value the plugins' filter chips ask for.
    pub(super) fn apply_plugin_filters(&mut self) {
        if self.find.quick.marks.is_empty() {
            return;
        }
        use filemar_core::listing::filter::MarkValue;
        let marks = self.plugins.marks.clone();
        let mut view = std::mem::take(&mut self.view);
        for filter in &self.find.quick.marks {
            // A field's chip keeps the nodes whose cell shows the chosen text.
            let field = match &filter.value {
                MarkValue::Cell { column, text } => self.field_ranks(&filter.plugin, column).map(|r| (r, text)),
                MarkValue::Mark(_) => None,
            };
            match (field, &marks) {
                (Some((ranked, text)), _) => {
                    let wanted = ranked.labels.iter().position(|label| label.as_ref() == text).map(|at| at as u32);
                    view.retain(|&i| wanted.is_some() && ranked.ranks.get(i as usize).copied() == wanted);
                }
                (None, Some(marks)) => {
                    view.retain(|&i| marks.has_value(&filter.plugin, &filter.value, &self.plugin_key(i)));
                }
                (None, None) => view.clear(),
            }
        }
        self.view = view;
    }

    /// Groups the view by the plugin column, if "Group by" names one; `None` when it does not.
    pub(super) fn plugin_groups(&mut self) -> Option<Vec<GroupHead>> {
        let col = self.plugins.order.group.clone()?;
        if let Some(heads) = self.field_groups(&col) {
            return Some(heads);
        }
        let marks = self.plugins.marks.clone().unwrap_or_default();
        let present = marks.column_values(&col.plugin, &col.column);
        // Values with the same label (a cell text named like a mark) form one group.
        let mut labels: Vec<SharedString> = Vec::with_capacity(present.len() + 1);
        let mut ranks: HashMap<&str, u32> = HashMap::with_capacity(present.len());
        for v in &present {
            ranks.entry(v.label.as_ref()).or_insert_with(|| {
                labels.push(v.label.clone());
                labels.len() as u32 - 1
            });
        }
        let none = labels.len() as u32;
        labels.push(t("Unspecified").into());
        let mut view = std::mem::take(&mut self.view);
        let heads = group::group_with(&mut view, |i| {
            let key = self.plugin_key(i);
            let label = marks.item_label(&col.plugin, &col.column, &key);
            let rank = label.and_then(|l| ranks.get(l.as_ref()).copied()).unwrap_or(none);
            (rank, GroupLabel::Custom(rank))
        });
        self.view = view;
        self.plugins.order.group_labels = labels;
        Some(heads)
    }

    /// The label of a plugin group (`GroupLabel::Custom`).
    pub(super) fn plugin_group_label(&self, i: u32) -> &str {
        self.plugins.order.group_labels.get(i as usize).map_or("", |s| s.as_ref())
    }
}

impl FileList {
    /// Whether the plugin column has values in the shown folder (its sort, group and filter entries apply here): a
    /// field where the shown container's profile lists it or its plugin gave items of the folder values for it,
    /// another column where its plugin has data for the folder.
    pub fn has_plugin_column(&self, column: &crate::plugins::view::PluginColumn) -> bool {
        let marks = self.plugins.marks.as_ref();
        if column.field {
            return self.shows_field(&column.plugin, &column.id)
                || marks.is_some_and(|m| m.uses(&column.plugin, &column.id));
        }
        marks.is_some_and(|m| m.has(&column.plugin))
    }

    /// The values of a plugin column the shown folder's items have, with their counts (a filter chip's choices).
    pub fn plugin_column_values(&self, plugin: &str, column: &str) -> Vec<ColumnValue> {
        if let Some(values) = self.field_values(plugin, column) {
            return values;
        }
        self.plugins.marks.as_ref().map(|m| m.column_values(plugin, column)).unwrap_or_default()
    }
}

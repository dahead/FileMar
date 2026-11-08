//! Sorting, grouping and filtering by plugins' columns (API 0.4): the values are the texts of the items' marks in
//! the plugins' folder data ([`crate::plugins::folders`]), read once per change – never per row while painting.
//! The columns are named by their settings key (`plugin.<plugin id>.<column id>`); [`FileList::sync_plugins`]
//! resolves the keys at the start of a paint and orders the list again when the folder data changed.

use super::FileList;
use crate::plugins::folders::FolderMarks;
use crate::plugins::view::ViewContributions;
use filemar_core::i18n::t;
use filemar_core::listing::custom;
use filemar_core::listing::group::{self, GroupHead, GroupLabel};
use gpui::{Context, SharedString};
use std::borrow::Cow;
use std::collections::HashMap;

/// A plugin column resolved from its key: plugin id and column id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ColumnRef {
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
    real: &'a [std::path::PathBuf],
    in_plugin_folder: bool,
    item: u32,
) -> Cow<'a, str> {
    match real.get(item as usize) {
        Some(path) if in_plugin_folder => path.to_string_lossy(),
        _ => Cow::Borrowed(listing.name(item as usize)),
    }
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
        key_of(&self.listing, &self.real, self.in_plugin_folder(), item)
    }

    /// Sorts `order` by the plugin column, if the list is sorted by one; true when it did.
    pub(super) fn sort_by_plugin(&mut self) -> bool {
        let Some(col) = self.plugins.order.sort.clone() else { return false };
        let marks = self.plugins.marks.clone().unwrap_or_default();
        let keys: Vec<Option<String>> =
            (0..self.listing.len() as u32).map(|i| self.column_text(&marks, &col, i)).collect();
        let mut order = std::mem::take(&mut self.order);
        custom::sort_by_text(&self.listing, &mut order, |i| keys[i as usize].as_deref(), self.sort.descending);
        self.order = order;
        true
    }

    /// The lowercase texts of item `item`'s marks in column `col`, joined; `None` without marks.
    fn column_text(&self, marks: &FolderMarks, col: &ColumnRef, item: u32) -> Option<String> {
        let key = self.plugin_key(item);
        let mut out: Option<String> = None;
        for mark in marks.marks(&col.plugin, &col.column, &key) {
            let text = out.get_or_insert_with(String::new);
            if !text.is_empty() {
                text.push_str(", ");
            }
            text.push_str(&mark.text.to_lowercase());
        }
        out
    }

    /// Drops the shown items that lack a mark the plugins' filter chips ask for.
    pub(super) fn apply_plugin_filters(&mut self) {
        if self.find.quick.marks.is_empty() {
            return;
        }
        let Some(marks) = self.plugins.marks.clone() else {
            self.view.clear();
            return;
        };
        let filters = &self.find.quick.marks;
        let mut view = std::mem::take(&mut self.view);
        view.retain(|&i| {
            let key = self.plugin_key(i);
            filters.iter().all(|f| marks.has_mark(&f.plugin, &f.mark, &key))
        });
        self.view = view;
    }

    /// Groups the view by the plugin column, if "Group by" names one; `None` when it does not.
    pub(super) fn plugin_groups(&mut self) -> Option<Vec<GroupHead>> {
        let col = self.plugins.order.group.clone()?;
        let marks = self.plugins.marks.clone().unwrap_or_default();
        let present = marks.column_marks(&col.plugin, &col.column);
        let mut labels: Vec<SharedString> = present.iter().map(|(m, _)| m.sort_label()).collect();
        let ranks: HashMap<&str, u32> =
            present.iter().enumerate().map(|(r, (m, _))| (m.id.as_str(), r as u32)).collect();
        let none = labels.len() as u32;
        labels.push(t("Unspecified").into());
        let mut view = std::mem::take(&mut self.view);
        let heads = group::group_with(&mut view, |i| {
            let key = self.plugin_key(i);
            let rank = marks.marks(&col.plugin, &col.column, &key).find_map(|m| ranks.get(m.id.as_str()).copied());
            let rank = rank.unwrap_or(none);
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
    /// Whether `plugin` has data for the shown folder (its columns' sort, group and filter entries apply here).
    pub fn plugin_has_data(&self, plugin: &str) -> bool {
        self.plugins.marks.as_ref().is_some_and(|m| m.has(plugin))
    }

    /// The marks of a plugin column the shown items have, with their counts (a filter chip's choices).
    pub fn plugin_column_marks(
        &self,
        plugin: &str,
        column: &str,
    ) -> Vec<(std::sync::Arc<crate::plugins::view::PluginMark>, usize)> {
        self.plugins.marks.as_ref().map(|m| m.column_marks(plugin, column)).unwrap_or_default()
    }
}

//! What a plugin changes on a list (API 0.5 `tab_action`): its sort order and its grouping. A grouping a plugin
//! sets is the list's own until the user chooses one for it (`sync_settings` leaves it alone meanwhile); without
//! one the list follows the settings' grouping like every list.

use super::FileList;
use filemar_core::listing::group::GroupBy;
use filemar_core::listing::sort::SortOrder;
use gpui::Context;

impl FileList {
    /// Sorts by `sort`, or by the plugin column `column` (settings key) in `sort`'s direction.
    pub fn sort_for_plugin(&mut self, sort: SortOrder, column: Option<String>, cx: &mut Context<Self>) {
        match column {
            Some(key) => self.set_plugin_sort(Some(key), sort.descending, cx),
            None => {
                if self.plugin_sort.is_some() {
                    self.set_plugin_sort(None, sort.descending, cx);
                }
                self.set_sort(sort, cx);
            }
        }
    }

    /// Groups the list by `group_by`, or by the plugin column `column` (settings key; empty: none), from now on
    /// regardless of the settings' grouping.
    pub fn set_own_grouping(&mut self, group_by: GroupBy, column: String, cx: &mut Context<Self>) {
        self.group_override = true;
        if self.group_by_plugin != column {
            self.group_by_plugin = column;
            self.plugins.order.dirty = true;
        }
        self.group_by = group_by;
        self.rebuild_view();
        cx.notify();
    }

    /// The user chose a grouping: the list follows the settings' grouping again.
    pub fn end_own_grouping(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.group_override) {
            self.sync_settings(cx);
            cx.notify();
        }
    }

    /// The list's grouping: a built-in one and the plugin column (settings key, empty: none) that takes precedence.
    pub fn grouping(&self) -> (GroupBy, &str) {
        (self.group_by, &self.group_by_plugin)
    }
}

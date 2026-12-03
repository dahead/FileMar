//! Queries over an order of tabs (a window's tabs left to right): where a tab stands, how many are pinned, where a
//! group's members stand. `TabStrip` answers them for its own order; the split views and the group places, which
//! read the order without owning it, call them on the slice they are given.

use super::tab::{Tab, TabId};
use filemar_core::session::GroupId;
use std::ops::Range;

/// Index of tab `id`.
pub(super) fn position_of(tabs: &[Tab], id: TabId) -> Option<usize> {
    tabs.iter().position(|t| t.id() == id)
}

/// Number of pinned tabs (they stand first).
pub(super) fn pinned_count(tabs: &[Tab]) -> usize {
    tabs.iter().take_while(|t| t.pinned()).count()
}

/// Index range of the members of group `id` (empty if it has none; members stand together).
pub(super) fn group_span(tabs: &[Tab], id: &GroupId) -> Range<usize> {
    let Some(start) = tabs.iter().position(|t| t.group() == Some(id)) else { return 0..0 };
    let len = tabs[start..].iter().take_while(|t| t.group() == Some(id)).count();
    start..start + len
}

//! Changing a list's selection ([`Selecting`], from `ListCore::select`): the gestures of clicks, keys and the
//! rubber band over the shown items. What only follows the items (growing with them, emptying, leaving what is not
//! shown) is the core's own business and not reachable here.

use super::list_core::ListCore;
use filemar_fs::listing::{ItemIx, Row, Rows, SelectGesture, SelectMode, Selection};

/// The selection of a list for a change, beside its shown items.
pub struct Selecting<'a> {
    sel: &'a mut Selection,
    view: &'a [ItemIx],
}

impl ListCore {
    /// The selection for a change.
    pub fn select(&mut self) -> Selecting<'_> {
        Selecting { sel: &mut self.sel, view: self.shown.view() }
    }
}

impl Selecting<'_> {
    /// Unselects everything; cursor and anchor stay.
    pub fn clear(&mut self) {
        self.sel.clear();
    }

    /// Selects or unselects `item`.
    pub fn set(&mut self, item: ItemIx, on: bool) {
        self.sel.set(item, on);
    }

    /// Selects `items` and nothing else; cursor and anchor stay.
    pub fn exactly(&mut self, items: impl IntoIterator<Item = ItemIx>) {
        self.sel.select_exactly(items);
    }

    /// Plain click: only `item`, which also becomes cursor and anchor.
    pub fn only(&mut self, item: ItemIx) {
        self.sel.select_only(item);
    }

    /// Ctrl+click: toggles `item`, which becomes cursor and anchor.
    pub fn toggle(&mut self, item: ItemIx) {
        self.sel.toggle(item);
    }

    /// `gesture` with `item` ([`Selection::pick`]).
    pub fn pick(&mut self, item: ItemIx, gesture: SelectGesture) {
        self.sel.pick(item, gesture);
    }

    pub fn set_cursor(&mut self, cursor: Option<ItemIx>) {
        self.sel.set_cursor(cursor);
    }

    pub fn set_anchor(&mut self, anchor: Option<ItemIx>) {
        self.sel.set_anchor(anchor);
    }

    /// Shift(+Ctrl)+click: the shown rows from the anchor to `row` ([`Selection::select_range`]).
    pub fn range(&mut self, row: Row, mode: SelectMode) {
        self.sel.select_range(self.view, row, mode);
    }

    /// Shift(+Ctrl)+click in a view's own order of the shown items (the timeline's by date): the items of `order`
    /// from the anchor to `row`.
    pub fn range_in(&mut self, order: &[ItemIx], row: Row, mode: SelectMode) {
        self.sel.select_range(order, row, mode);
    }

    /// Selects the shown items in `rows` (a group): only them, or added to the selection; the first becomes cursor
    /// and anchor.
    pub fn rows(&mut self, rows: Rows, mode: SelectMode) {
        let items = rows.items(self.view);
        match mode {
            SelectMode::Replace => self.sel.select_exactly(items.iter().copied()),
            SelectMode::Add => items.iter().for_each(|&item| self.sel.set(item, true)),
        }
        if let Some(&first) = items.first() {
            self.sel.set_cursor(Some(first));
            self.sel.set_anchor(Some(first));
        }
    }

    /// Selects every shown item.
    pub fn all(&mut self) {
        self.sel.select_all(self.view);
    }

    /// Selects the shown items that were not selected, and only those.
    pub fn invert(&mut self) {
        self.sel.invert(self.view);
    }

    /// Starts a rubber band ([`Selection::begin_band`]).
    pub fn begin_band(&mut self, mode: SelectMode) {
        self.sel.begin_band(mode);
    }

    /// The band start state plus the items in the band ([`Selection::apply_band`]).
    pub fn apply_band(&mut self, items: impl Iterator<Item = ItemIx>) {
        self.sel.apply_band(items);
    }

    pub fn end_band(&mut self) {
        self.sel.end_band();
    }
}

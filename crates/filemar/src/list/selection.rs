//! Selection of the file list, by item index (it survives sorting and filtering). The cursor is the focused item
//! (keyboard navigation, type-ahead); the anchor is where Shift ranges start.

use filemar_core::listing::ItemIx;

#[derive(Default)]
pub struct Selection {
    selected: Vec<bool>,
    count: usize,
    pub cursor: Option<ItemIx>,
    pub anchor: Option<ItemIx>,
    /// Selection when the rubber band started (Ctrl+band adds to it). The items can change while the band is
    /// dragged (a folder still loading, search hits, the watcher, a reload): `apply_band` brings it to the
    /// selection's size, `reset` empties it.
    band_base: Vec<bool>,
    /// Bumped whenever the selection changes (the window's bars rebuild only then).
    pub version: u64,
}

impl Selection {
    /// Makes room for `len` items (new items are not selected).
    pub fn resize(&mut self, len: usize) {
        self.selected.resize(len, false);
    }

    pub fn reset(&mut self, len: usize) {
        self.selected.clear();
        self.selected.resize(len, false);
        // Other items now: what a band started with says nothing about them.
        self.band_base.fill(false);
        self.count = 0;
        self.cursor = None;
        self.anchor = None;
        self.version = self.version.wrapping_add(1);
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn is_selected(&self, item: ItemIx) -> bool {
        self.selected.get(item.as_usize()).copied().unwrap_or(false)
    }

    pub fn set(&mut self, item: ItemIx, on: bool) {
        let slot = &mut self.selected[item.as_usize()];
        if *slot != on {
            *slot = on;
            self.version = self.version.wrapping_add(1);
            if on {
                self.count += 1;
            } else {
                self.count -= 1;
            }
        }
    }

    pub fn clear(&mut self) {
        if self.count > 0 {
            self.selected.fill(false);
            self.count = 0;
            self.version = self.version.wrapping_add(1);
        }
    }

    /// Deselects what is not in `view`: items a filter or "hidden items" took out of sight stay out of the
    /// selection too – commands and the status bar count what the user sees.
    pub fn keep_only(&mut self, view: &[ItemIx]) {
        if self.count == 0 {
            return;
        }
        let shown = view.iter().filter(|&&i| self.is_selected(i)).count();
        if shown == self.count {
            return;
        }
        let mut kept = vec![false; self.selected.len()];
        for &i in view {
            if self.is_selected(i) {
                kept[i.as_usize()] = true;
            }
        }
        self.selected = kept;
        self.count = shown;
        self.cursor = self.cursor.filter(|&i| self.selected.get(i.as_usize()) == Some(&true));
        self.anchor = self.anchor.filter(|&i| self.selected.get(i.as_usize()) == Some(&true));
        self.version = self.version.wrapping_add(1);
    }

    /// Plain click: only this item, which also becomes cursor and anchor.
    pub fn select_only(&mut self, item: ItemIx) {
        self.clear();
        self.set(item, true);
        self.cursor = Some(item);
        self.anchor = Some(item);
    }

    /// Ctrl+click: toggles the item.
    pub fn toggle(&mut self, item: ItemIx) {
        self.set(item, !self.is_selected(item));
        self.cursor = Some(item);
        self.anchor = Some(item);
    }

    /// Shift(+Ctrl)+click: the rows from the anchor to `row`; without `add` everything else is deselected.
    pub fn select_range(&mut self, view: &[ItemIx], row: usize, add: bool) {
        let anchor_row = self.anchor.and_then(|a| row_of(view, a)).unwrap_or(row);
        if !add {
            self.clear();
        }
        let (a, b) = if anchor_row <= row { (anchor_row, row) } else { (row, anchor_row) };
        for &item in &view[a..=b] {
            self.set(item, true);
        }
        self.cursor = Some(view[row]);
        if self.anchor.is_none() {
            self.anchor = Some(view[row]);
        }
    }

    pub fn select_all(&mut self, view: &[ItemIx]) {
        for &item in view {
            self.set(item, true);
        }
    }

    pub fn invert(&mut self, view: &[ItemIx]) {
        for &item in view {
            self.set(item, !self.is_selected(item));
        }
    }

    /// Selected items in `view` order.
    pub fn in_order<'a>(&'a self, view: &'a [ItemIx]) -> impl Iterator<Item = ItemIx> + 'a {
        view.iter().copied().filter(|&i| self.is_selected(i))
    }

    /// Starts a rubber band: `add` keeps the current selection (Ctrl), otherwise it starts empty.
    pub fn begin_band(&mut self, add: bool) {
        if !add {
            self.clear();
        }
        self.band_base.clone_from(&self.selected);
    }

    /// Sets the selection to the band start state plus (Ctrl: toggled by) the items in the band.
    pub fn apply_band(&mut self, items: impl Iterator<Item = ItemIx>, toggle: bool) {
        // Items that came (or went) since the band started: not selected at its start.
        self.band_base.resize(self.selected.len(), false);
        self.selected.copy_from_slice(&self.band_base);
        self.count = self.selected.iter().filter(|&&s| s).count();
        self.version = self.version.wrapping_add(1);
        for item in items {
            let on = if toggle { !self.band_base[item.as_usize()] } else { true };
            self.set(item, on);
        }
    }

    pub fn end_band(&mut self) {
        self.band_base = Vec::new();
    }
}

/// Row of `item` in `view` (linear; used for single lookups on key presses, not per frame for every row).
pub fn row_of(view: &[ItemIx], item: ItemIx) -> Option<usize> {
    view.iter().position(|&i| i == item)
}

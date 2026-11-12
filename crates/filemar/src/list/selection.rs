//! Selection of the file list, by item index (it survives sorting and filtering). The cursor is the focused item
//! (keyboard navigation, type-ahead); the anchor is where Shift ranges start.

/// How items a plugin names change the selection (`SELECT_REPLACE` … `SELECT_TOGGLE`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectMode {
    /// The items become the selection.
    Replace,
    Add,
    Remove,
    Toggle,
}

#[derive(Default)]
pub struct Selection {
    selected: Vec<bool>,
    count: usize,
    pub cursor: Option<u32>,
    pub anchor: Option<u32>,
    /// Selection when the rubber band started (Ctrl+band adds to it). The items can change while the band is
    /// dragged (a folder still loading, search hits, the watcher, a reload): `apply_band` brings it to the
    /// selection's size, `reset` empties it.
    band_base: Vec<bool>,
    /// Bumped whenever the selection changes (plugins hear about changes).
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

    pub fn is_selected(&self, item: u32) -> bool {
        self.selected.get(item as usize).copied().unwrap_or(false)
    }

    pub fn set(&mut self, item: u32, on: bool) {
        let slot = &mut self.selected[item as usize];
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
    pub fn keep_only(&mut self, view: &[u32]) {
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
                kept[i as usize] = true;
            }
        }
        self.selected = kept;
        self.count = shown;
        self.cursor = self.cursor.filter(|&i| self.selected.get(i as usize) == Some(&true));
        self.anchor = self.anchor.filter(|&i| self.selected.get(i as usize) == Some(&true));
        self.version = self.version.wrapping_add(1);
    }

    /// Plain click: only this item, which also becomes cursor and anchor.
    pub fn select_only(&mut self, item: u32) {
        self.clear();
        self.set(item, true);
        self.cursor = Some(item);
        self.anchor = Some(item);
    }

    /// Ctrl+click: toggles the item.
    pub fn toggle(&mut self, item: u32) {
        self.set(item, !self.is_selected(item));
        self.cursor = Some(item);
        self.anchor = Some(item);
    }

    /// Shift(+Ctrl)+click: the rows from the anchor to `row`; without `add` everything else is deselected.
    pub fn select_range(&mut self, view: &[u32], row: usize, add: bool) {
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

    pub fn select_all(&mut self, view: &[u32]) {
        for &item in view {
            self.set(item, true);
        }
    }

    pub fn invert(&mut self, view: &[u32]) {
        for &item in view {
            self.set(item, !self.is_selected(item));
        }
    }

    /// Changes the selection by `items` as `mode` says; returns how many items there were and the first one.
    pub fn apply(&mut self, mode: SelectMode, items: impl IntoIterator<Item = u32>) -> (u64, Option<u32>) {
        if mode == SelectMode::Replace {
            self.clear();
        }
        let (mut count, mut first) = (0, None);
        for item in items {
            let on = match mode {
                SelectMode::Replace | SelectMode::Add => true,
                SelectMode::Remove => false,
                SelectMode::Toggle => !self.is_selected(item),
            };
            self.set(item, on);
            first.get_or_insert(item);
            count += 1;
        }
        (count, first)
    }

    /// Selected items in `view` order.
    pub fn in_order<'a>(&'a self, view: &'a [u32]) -> impl Iterator<Item = u32> + 'a {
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
    pub fn apply_band(&mut self, items: impl Iterator<Item = u32>, toggle: bool) {
        // Items that came (or went) since the band started: not selected at its start.
        self.band_base.resize(self.selected.len(), false);
        self.selected.copy_from_slice(&self.band_base);
        self.count = self.selected.iter().filter(|&&s| s).count();
        self.version = self.version.wrapping_add(1);
        for item in items {
            let on = if toggle { !self.band_base[item as usize] } else { true };
            self.set(item, on);
        }
    }

    pub fn end_band(&mut self) {
        self.band_base = Vec::new();
    }
}

/// Row of `item` in `view` (linear; used for single lookups on key presses, not per frame for every row).
pub fn row_of(view: &[u32], item: u32) -> Option<usize> {
    view.iter().position(|&i| i == item)
}

#[cfg(test)]
mod tests {
    use super::{SelectMode, Selection};

    /// The items change while a band is dragged: more items (a folder still loading, a new file), then other
    /// items (a reload). This panicked in `copy_from_slice`, with Ctrl also by indexing the saved selection.
    #[test]
    fn band_follows_a_changing_item_count() {
        for toggle in [false, true] {
            let mut sel = selection(&[0, 1]);
            sel.begin_band(true);
            sel.resize(9);
            sel.apply_band([1, 7].into_iter(), toggle);
            let expected: &[u32] = if toggle { &[0, 7] } else { &[0, 1, 7] };
            assert_eq!((0..9).filter(|&i| sel.is_selected(i)).collect::<Vec<_>>(), expected, "toggle {toggle}");
            assert_eq!(sel.count(), expected.len());

            sel.reset(3);
            sel.apply_band([2].into_iter(), toggle);
            assert_eq!(selected(&sel), [2], "after a reload, toggle {toggle}");
            assert_eq!(sel.count(), 1);
            sel.end_band();
        }
    }

    fn selection(selected: &[u32]) -> Selection {
        let mut sel = Selection::default();
        sel.reset(6);
        for &i in selected {
            sel.set(i, true);
        }
        sel
    }

    fn selected(sel: &Selection) -> Vec<u32> {
        (0..6).filter(|&i| sel.is_selected(i)).collect()
    }

    #[test]
    fn items_out_of_view_leave_the_selection() {
        let mut sel = selection(&[0, 1, 4]);
        (sel.cursor, sel.anchor) = (Some(4), Some(1));
        let version = sel.version;
        sel.keep_only(&[0, 1, 2, 4, 5]);
        assert_eq!((selected(&sel), sel.version), (vec![0, 1, 4], version), "all in view: nothing changes");
        sel.keep_only(&[1, 2, 3]);
        assert_eq!((selected(&sel), sel.count()), (vec![1], 1));
        assert_eq!((sel.cursor, sel.anchor), (None, Some(1)));
        assert_ne!(sel.version, version);
    }

    #[test]
    fn modes_change_the_selection() {
        let cases = [
            (SelectMode::Replace, vec![1, 2, 3]),
            (SelectMode::Add, vec![0, 1, 2, 3]),
            (SelectMode::Remove, vec![0]),
            (SelectMode::Toggle, vec![0, 2, 3]),
        ];
        for (mode, expected) in cases {
            let mut sel = selection(&[0, 1]);
            let version = sel.version;
            assert_eq!(sel.apply(mode, [1, 2, 3]), (3, Some(1)), "{mode:?}");
            assert_eq!(selected(&sel), expected, "{mode:?}");
            assert_eq!(sel.count(), expected.len(), "{mode:?}");
            assert_ne!(sel.version, version, "{mode:?}");
        }
    }

    #[test]
    fn nothing_to_apply_keeps_the_version() {
        let mut sel = selection(&[]);
        let version = sel.version;
        assert_eq!(sel.apply(SelectMode::Replace, []), (0, None));
        assert_eq!(sel.version, version);
    }
}

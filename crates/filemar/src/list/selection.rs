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
    /// Selection when the rubber band started (Ctrl+band adds to it).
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

//! The list's shown items as plain index logic: which items of a folder are shown, in which order
//! ([`shown_order`]), and which of them are selected ([`Selection`]). Both work on item indices, so they survive
//! sorting and filtering, and allocate nothing per item.

use super::{FileItem, Filter, ItemIx, ItemVec, Listing, Row, Rows};

/// Whether a list shows hidden items.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Hidden {
    Show,
    #[default]
    Hide,
}

impl Hidden {
    /// From the stored setting `show_hidden`.
    pub fn from_show_hidden(show_hidden: bool) -> Hidden {
        if show_hidden { Hidden::Show } else { Hidden::Hide }
    }

    /// Whether an item that is hidden (`item_hidden`) or not is shown.
    pub fn shows(self, item_hidden: bool) -> bool {
        match self {
            Hidden::Show => true,
            Hidden::Hide => !item_hidden,
        }
    }
}

/// Whether a list shows the entries a folder lists a second time
/// ([`FileSystemError::DuplicateEntry`](super::FileSystemError::DuplicateEntry)).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DuplicateEntries {
    Show,
    #[default]
    Hide,
}

impl DuplicateEntries {
    /// From the stored setting `show_duplicate_entries`.
    pub fn from_show_duplicate_entries(show: bool) -> DuplicateEntries {
        if show { DuplicateEntries::Show } else { DuplicateEntries::Hide }
    }

    /// Whether an item that is a duplicate entry (`item_duplicate`) or not is shown.
    pub fn shows(self, item_duplicate: bool) -> bool {
        match self {
            DuplicateEntries::Show => true,
            DuplicateEntries::Hide => !item_duplicate,
        }
    }
}

/// Which of a folder's items a list shows before any filter: the hidden ones and the duplicate entries, each by its
/// own switch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Visibility {
    pub hidden: Hidden,
    pub duplicates: DuplicateEntries,
}

impl Visibility {
    pub fn shows(self, item: &FileItem) -> bool {
        self.hidden.shows(item.is_hidden()) && self.duplicates.shows(item.is_duplicate_entry())
    }

    /// Every item of `l` is shown: none needs to be looked at.
    fn shows_all(self, l: &Listing) -> bool {
        self.hidden == Hidden::Show && (self.duplicates == DuplicateEntries::Show || l.duplicate_entries() == 0)
    }
}

/// How a Shift range or a rubber band treats the items selected before it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SelectMode {
    /// The gesture's items replace the selection.
    #[default]
    Replace,
    /// The gesture works on top of the selection (Ctrl): a range adds its items, a band toggles what it covers.
    Add,
}

/// What a click or key does with the one item it reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SelectGesture {
    /// Only this item is selected (a plain click).
    Only,
    /// The item is selected or deselected, the rest stays (Ctrl).
    Toggle,
    /// The item is added, the rest stays (Shift on a view without rows to span).
    Add,
}

/// The shown order into `out` (replaced, its storage kept): the items of `order` (all items, sorted) that are
/// visible by `visibility` (hidden items, duplicate entries) and pass `filter` (`None`: every item), or are folders
/// `keep` holds on to although the filter drops them (the landscape's folders with matches below them).
pub fn shown_order(
    l: &Listing,
    order: &[ItemIx],
    visibility: Visibility,
    filter: Option<&Filter>,
    keep: impl Fn(ItemIx) -> bool,
    out: &mut Vec<ItemIx>,
) {
    out.clear();
    if filter.is_none() && visibility.shows_all(l) {
        out.extend_from_slice(order);
        return;
    }
    // Tested in arena order, then picked in `order`: walking a sorted order touches the items and names at random,
    // a cache miss each (100k items: ~10 ms instead of ~1 ms); the bitmap of one bit per item stays in the cache.
    let visible = |i: ItemIx| visibility.shows(&l[i]);
    let mut shown = vec![0u64; l.items().len().div_ceil(64)];
    for i in l.ixs() {
        if visible(i) && filter.is_none_or(|f| f.matches(l, i) || keep(i)) {
            shown[i.as_usize() / 64] |= 1 << (i.as_usize() % 64);
        }
    }
    out.extend(order.iter().copied().filter(|i| shown[i.as_usize() / 64] >> (i.as_usize() % 64) & 1 != 0));
}

/// The selection of a list, by item index (it survives sorting and filtering). The cursor is the focused item
/// (keyboard navigation, type-ahead); the anchor is where Shift ranges start.
#[derive(Default)]
pub struct Selection {
    selected: ItemVec<bool>,
    count: usize,
    cursor: Option<ItemIx>,
    anchor: Option<ItemIx>,
    /// Selection when the rubber band started (Ctrl+band adds to it). The items can change while the band is
    /// dragged (a folder still loading, search hits, the watcher, a reload): `apply_band` brings it to the
    /// selection's size, `reset` empties it.
    band_base: ItemVec<bool>,
    /// How the band being dragged treats `band_base`.
    band_mode: SelectMode,
    /// Bumped whenever the selection changes (the window's bars rebuild only then).
    version: u64,
}

impl Selection {
    /// The focused item.
    pub fn cursor(&self) -> Option<ItemIx> {
        self.cursor
    }

    pub fn set_cursor(&mut self, cursor: Option<ItemIx>) {
        self.cursor = cursor;
    }

    /// Where Shift ranges start.
    pub fn anchor(&self) -> Option<ItemIx> {
        self.anchor
    }

    pub fn set_anchor(&mut self, anchor: Option<ItemIx>) {
        self.anchor = anchor;
    }

    /// Changes whenever the selected items change.
    pub fn version(&self) -> u64 {
        self.version
    }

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

    /// Items leave the list whose shown items still are `view`: `gone` are unselected. A cursor on one of them goes to
    /// the nearest item that stays ([`nearest_first`]), so the keyboard goes on where the user was; an anchor on one
    /// of them goes to the cursor.
    pub fn leave(&mut self, gone: &[ItemIx], view: &[ItemIx], stays: impl Fn(ItemIx) -> bool) {
        for &i in gone {
            self.set(i, false);
        }
        if let Some(cursor) = self.cursor.filter(|&c| !stays(c)) {
            self.cursor = nearest_first(view, cursor).find(|&i| stays(i));
        }
        if self.anchor.is_some_and(|a| !stays(a)) {
            self.anchor = self.cursor;
        }
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn is_selected(&self, item: ItemIx) -> bool {
        self.selected.get(item).copied().unwrap_or(false)
    }

    pub fn set(&mut self, item: ItemIx, on: bool) {
        let slot = &mut self.selected[item];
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
        let mut kept = ItemVec::filled(self.selected.len(), false);
        for &i in view {
            if self.is_selected(i) {
                kept[i] = true;
            }
        }
        self.selected = kept;
        self.count = shown;
        self.cursor = self.cursor.filter(|&i| self.selected.get(i) == Some(&true));
        self.anchor = self.anchor.filter(|&i| self.selected.get(i) == Some(&true));
        self.version = self.version.wrapping_add(1);
    }

    /// Selects `items` and nothing else; cursor and anchor stay.
    pub fn select_exactly(&mut self, items: impl IntoIterator<Item = ItemIx>) {
        self.clear();
        for item in items {
            self.set(item, true);
        }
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

    /// `gesture` with `item`, which becomes the cursor (and, but for [`SelectGesture::Add`], the anchor).
    pub fn pick(&mut self, item: ItemIx, gesture: SelectGesture) {
        match gesture {
            SelectGesture::Only => self.select_only(item),
            SelectGesture::Toggle => self.toggle(item),
            SelectGesture::Add => {
                self.set(item, true);
                self.set_cursor(Some(item));
            }
        }
    }

    /// Shift(+Ctrl)+click: the rows from the anchor to `row`; with [`SelectMode::Replace`] everything else is
    /// deselected.
    pub fn select_range(&mut self, view: &[ItemIx], row: Row, mode: SelectMode) {
        let anchor_row = self.anchor.and_then(|a| row_of(view, a)).unwrap_or(row);
        match mode {
            SelectMode::Replace => self.clear(),
            SelectMode::Add => {}
        }
        let (a, b) = if anchor_row <= row { (anchor_row, row) } else { (row, anchor_row) };
        for &item in Rows::new(a, b.forward(1)).items(view) {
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

    /// Starts a rubber band: [`SelectMode::Add`] keeps the current selection (Ctrl), otherwise it starts empty.
    pub fn begin_band(&mut self, mode: SelectMode) {
        match mode {
            SelectMode::Replace => self.clear(),
            SelectMode::Add => {}
        }
        self.band_mode = mode;
        self.band_base.clone_from(&self.selected);
    }

    /// Sets the selection to the band start state plus the items in the band ([`SelectMode::Add`]: toggled by
    /// them).
    pub fn apply_band(&mut self, items: impl Iterator<Item = ItemIx>) {
        // Items that came (or went) since the band started: not selected at its start.
        self.band_base.resize(self.selected.len(), false);
        self.selected.clone_from(&self.band_base);
        self.count = self.selected.iter().filter(|&&s| s).count();
        self.version = self.version.wrapping_add(1);
        for item in items {
            let on = match self.band_mode {
                SelectMode::Replace => true,
                SelectMode::Add => !self.band_base[item],
            };
            self.set(item, on);
        }
    }

    pub fn end_band(&mut self) {
        self.band_base = ItemVec::new();
        self.band_mode = SelectMode::Replace;
    }
}

/// The items of `view` in the order in which they take over the cursor of `item`: itself, those after it, then those
/// before it from the nearest on. None when `item` is not in `view`.
pub fn nearest_first(view: &[ItemIx], item: ItemIx) -> impl Iterator<Item = ItemIx> + '_ {
    let (before, after) = row_of(view, item).map_or((&[][..], &[][..]), |row| view.split_at(row.as_usize()));
    after.iter().chain(before.iter().rev()).copied()
}

/// Row of `item` in `view` (linear; used for single lookups on key presses, not per frame for every row).
pub fn row_of(view: &[ItemIx], item: ItemIx) -> Option<Row> {
    view.iter().position(|&i| i == item).map(Row::new)
}

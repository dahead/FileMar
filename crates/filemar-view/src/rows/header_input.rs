//! What the pointer does with the column header: a click sorts, dragging a border moves width between its two
//! columns (the name fills the rest), a double click on a border gives the column its auto width again, dragging a
//! header reorders (the others show the insertion point). The header changes only itself; what the list has to do
//! (save widths or the order in the folder's look, sort) it answers as a [`HeaderUse`].

use super::header::{ColumnWidth, Header, HeaderGesture, ShownColumn, sort_key};
use super::widths;
use filemar_core::settings::Column;
use filemar_fs::listing::SortKey;
use filemar_ui_base::geom::V2;

/// Pointer movement before a pressed header starts moving.
const DRAG_THRESHOLD: f32 = 4.0;

/// A press of the primary button, by how many came in quick succession.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Single,
    /// The second press of a double click.
    Double,
}

impl Click {
    /// The press that is number `count` in a row, as the window counts them.
    pub fn of(count: usize) -> Click {
        if count == 2 { Click::Double } else { Click::Single }
    }
}

/// What the header did with a pointer event, and what the list has to do for it.
pub enum HeaderUse {
    /// Not the header's: the body gets it.
    Ignored,
    /// The header took it; nothing changed that shows.
    Taken,
    /// The header took it and looks different: repaint.
    Repaint,
    /// The column loses the width the user gave it (back to its auto width); repaint.
    ResetWidth(Column),
    /// Save these widths the user gave (the name's never: it fills the rest).
    SaveWidths(Vec<ColumnWidth>),
    /// The column of this key was clicked: sort by it.
    Sort(SortKey),
    /// `column` was dropped before the shown column at `slot` ([`reorder`]); repaint.
    Move { column: Column, slot: usize },
}

impl Header {
    /// Primary press at window position `p`.
    pub fn press(&mut self, p: V2, click: Click) -> HeaderUse {
        if !self.bar.contains(p) {
            return HeaderUse::Ignored;
        }
        match (self.grip_at(p), click) {
            (Some(c), Click::Double) => {
                // The column left of the border gets its auto width again; the name fills, so its right neighbor does.
                let i = self.cols.iter().position(|e| e.column == c).unwrap_or(0);
                let target = if c == Column::Name { self.cols.get(i + 1).map(|e| e.column) } else { Some(c) };
                if let Some(target) = target {
                    return HeaderUse::ResetWidth(target);
                }
            }
            (Some(column), Click::Single) => {
                let start = self.cols.iter().map(|c| ColumnWidth { column: c.column, width: c.width }).collect();
                self.gesture = HeaderGesture::Resizing { column, x: p.x, start, live: Vec::new() };
            }
            (None, Click::Single | Click::Double) => {
                if let Some(c) = self.column_at(p) {
                    self.gesture = HeaderGesture::Pressed { column: c.column, x: p.x, grab: p.x - (self.left + c.x) };
                }
            }
        }
        HeaderUse::Repaint
    }

    /// Whether a right press at `p` is on the header (the column menu).
    pub fn menu_at(&self, p: V2) -> bool {
        self.bar.contains(p)
    }

    /// Pointer moved with the primary button down.
    pub fn drag(&mut self, p: V2) -> HeaderUse {
        match &mut self.gesture {
            HeaderGesture::Idle => HeaderUse::Ignored,
            HeaderGesture::Resizing { column, x, start, live } => {
                let before = ColumnWidth::of(live, *column);
                widths::resize(start, *column, p.x - *x, live);
                // This list follows the pointer; the settings (and with them every other list) change on release.
                if ColumnWidth::of(live, *column) != before { HeaderUse::Repaint } else { HeaderUse::Taken }
            }
            &mut HeaderGesture::Pressed { column, x, grab } => {
                if (p.x - x).abs() >= DRAG_THRESHOLD {
                    self.gesture = HeaderGesture::Moving { column, grab };
                }
                HeaderUse::Repaint
            }
            HeaderGesture::Moving { .. } => HeaderUse::Repaint,
        }
    }

    /// Primary release: a click sorts, a moved column lands in its new place, a resize saves the widths it changed
    /// (not the name's: it fills the rest).
    pub fn release(&mut self, p: V2) -> HeaderUse {
        match std::mem::take(&mut self.gesture) {
            HeaderGesture::Idle => HeaderUse::Ignored,
            HeaderGesture::Resizing { start, live, .. } => {
                if live.is_empty() {
                    return HeaderUse::Taken;
                }
                let moved = |w: &ColumnWidth| {
                    ColumnWidth::of(&start, w.column).is_none_or(|before| (before - w.width).abs() > 0.01)
                };
                let changed = live.iter().filter(|w| w.column != Column::Name && moved(w)).copied().collect();
                HeaderUse::SaveWidths(changed)
            }
            HeaderGesture::Pressed { column, .. } => sort_key(column).map_or(HeaderUse::Taken, HeaderUse::Sort),
            HeaderGesture::Moving { column, .. } => HeaderUse::Move { column, slot: self.slot_at(p.x) },
        }
    }
}

/// Moves `column` in `columns` (the folder's look) before the column at `slot` of `shown` (the header's columns when
/// it was dropped), or to the end.
pub fn reorder(columns: &mut Vec<Column>, shown: &[ShownColumn], column: Column, slot: usize) {
    let from = shown.iter().position(|e| e.column == column).unwrap_or(0);
    let target = if slot > from { slot - 1 } else { slot };
    let before = shown.iter().map(|e| e.column).filter(|&x| x != column).nth(target);
    columns.retain(|&x| x != column);
    match before.and_then(|b| columns.iter().position(|&x| x == b)) {
        Some(pos) => columns.insert(pos, column),
        None => columns.push(column),
    }
}

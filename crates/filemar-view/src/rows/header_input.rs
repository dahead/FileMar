//! What the pointer does with the column header: a click sorts, dragging a border moves width between its two
//! columns (the name fills the rest), a double click on a border gives the column its auto width again, dragging a
//! header reorders (the others show the insertion point). The header changes only itself; what the list has to do
//! (save widths or the order in the folder's look, sort) it answers as a [`HeaderUse`].

use super::header::{Header, sort_key};
use super::widths;
use filemar_core::settings::Column;
use filemar_fs::listing::SortKey;
use filemar_ui_base::geom::V2;

/// Pointer movement before a pressed header starts moving.
const DRAG_THRESHOLD: f32 = 4.0;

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
    SaveWidths(Vec<(Column, f32)>),
    /// The column of this key was clicked: sort by it.
    Sort(SortKey),
    /// `column` was dropped before the shown column at `slot` ([`reorder`]); repaint.
    Move { column: Column, slot: usize },
}

impl Header {
    /// Primary press at window position `p` (`clicks`: 2 for a double click).
    pub fn press(&mut self, p: V2, clicks: usize) -> HeaderUse {
        if !self.bar.contains(p) {
            return HeaderUse::Ignored;
        }
        if let Some(c) = self.grip_at(p)
            && clicks == 2
        {
            // The column left of the border gets its auto width again; the name fills, so its right neighbor does.
            let i = self.cols.iter().position(|e| e.0 == c).unwrap_or(0);
            let target = if c == Column::Name { self.cols.get(i + 1).map(|e| e.0) } else { Some(c) };
            if let Some(target) = target {
                return HeaderUse::ResetWidth(target);
            }
        } else if let Some(c) = self.grip_at(p) {
            self.resize = Some((c, p.x));
            self.start.clear();
            self.start.extend(self.cols.iter().map(|&(c, _, w)| (c, w)));
            self.live.clear();
        } else if let Some((c, x)) = self.column_at(p) {
            self.press = Some((c, p.x, p.x - (self.left + x)));
        }
        HeaderUse::Repaint
    }

    /// Whether a right press at `p` is on the header (the column menu).
    pub fn menu_at(&self, p: V2) -> bool {
        self.bar.contains(p)
    }

    /// Pointer moved with the primary button down.
    pub fn drag(&mut self, p: V2) -> HeaderUse {
        if let Some((c, x0)) = self.resize {
            let width = |live: &[(Column, f32)]| live.iter().find(|e| e.0 == c).map(|e| e.1);
            let before = width(&self.live);
            widths::resize(&self.start, c, p.x - x0, &mut self.live);
            // This list follows the pointer; the settings (and with them every other list) change on release.
            return if width(&self.live) != before { HeaderUse::Repaint } else { HeaderUse::Taken };
        }
        if let Some((c, x0, grab)) = self.press
            && (p.x - x0).abs() >= DRAG_THRESHOLD
        {
            self.press = None;
            self.drag = Some((c, grab));
        }
        if self.drag.is_some() || self.press.is_some() { HeaderUse::Repaint } else { HeaderUse::Ignored }
    }

    /// Primary release: a click sorts, a moved column lands in its new place, a resize saves the widths it changed
    /// (not the name's: it fills the rest).
    pub fn release(&mut self, p: V2) -> HeaderUse {
        if self.resize.take().is_some() {
            if self.live.is_empty() {
                return HeaderUse::Taken;
            }
            let (live, start) = (&self.live, &self.start);
            let changed = live.iter().filter(|&&(c, w)| {
                c != Column::Name && start.iter().find(|e| e.0 == c).is_none_or(|e| (e.1 - w).abs() > 0.01)
            });
            let changed: Vec<(Column, f32)> = changed.copied().collect();
            self.live.clear();
            return HeaderUse::SaveWidths(changed);
        }
        if let Some((c, ..)) = self.press.take() {
            return sort_key(c).map_or(HeaderUse::Taken, HeaderUse::Sort);
        }
        if let Some((column, _)) = self.drag.take() {
            let left = self.left;
            let slot = self.cols.iter().take_while(|&&(_, x, w)| left + x + w / 2.0 < p.x).count();
            return HeaderUse::Move { column, slot };
        }
        HeaderUse::Ignored
    }
}

/// Moves `column` in `columns` (the folder's look) before the column at `slot` of `shown` (the header's columns when
/// it was dropped), or to the end.
pub fn reorder(columns: &mut Vec<Column>, shown: &[(Column, f32, f32)], column: Column, slot: usize) {
    let from = shown.iter().position(|e| e.0 == column).unwrap_or(0);
    let target = if slot > from { slot - 1 } else { slot };
    let before = shown.iter().map(|e| e.0).filter(|&x| x != column).nth(target);
    columns.retain(|&x| x != column);
    match before.and_then(|b| columns.iter().position(|&x| x == b)) {
        Some(pos) => columns.insert(pos, column),
        None => columns.push(column),
    }
}

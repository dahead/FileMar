//! What a piece stands for and what is selected. A volume of the first shelf and a subfolder's plate are the
//! list's own items, selected as in every view. A volume of a subfolder's shelf (a book or a box) is selected below
//! the folder (`list/deep.rs`), together with the list's own: every command, the clipboard and a drag take both.
//! A click selects one piece (Ctrl toggles, Shift the volumes from the last clicked one on, across the shelves
//! between as they stand on their boards). Also
//! opening a piece, the tooltips, where the context menu opens from the keyboard, the rename field and the folder a
//! drop goes into.

use super::super::deep::DeepItem;
use super::super::format::size_human;
use super::super::geom::{Rect, V2, v2};
use super::super::{FileList, ListEvent};
use super::Spot;
use crate::theme::{library as ts, metrics as m};
use gpui::Context;
use std::path::PathBuf;

impl FileList {
    /// The list item `spot` stands for: a volume of the first shelf, a subfolder's plate.
    pub(super) fn library_item(&self, spot: Spot) -> Option<u32> {
        let lib = &*self.views.library;
        match spot {
            Spot::Book(0, k) => lib.files.get(k as usize).copied(),
            Spot::Plate(s) if s > 0 => lib.dirs.get(s as usize - 1).copied(),
            _ => None,
        }
    }

    /// The shelf's folder and the item (in the shelf's listing) of a volume on a subfolder's shelf.
    fn library_deep_of(&self, spot: Spot) -> Option<(PathBuf, u32)> {
        let Spot::Book(s, k) = spot else { return None };
        if s == 0 {
            return None;
        }
        let read = self.library_shelf(s)?;
        Some((self.library_shelf_path(s)?, *read.shown.get(k as usize)?))
    }

    /// The path of what `spot` stands for and whether it is a folder (the end piece: its shelf's folder).
    pub(super) fn library_path(&self, spot: Spot) -> Option<(PathBuf, bool)> {
        if let Some(item) = self.library_item(spot) {
            return Some((self.item_path(item as usize), self.core.listing.item(item as usize).is_dir()));
        }
        match spot {
            Spot::Plate(s) | Spot::More(s) => Some((self.library_shelf_path(s)?, true)),
            Spot::Book(s, _) => {
                let (folder, i) = self.library_deep_of(spot)?;
                let listing = &self.library_shelf(s)?.shelf.listing;
                Some((folder.join(listing.os_name(i as usize)), listing.item(i as usize).is_dir()))
            }
        }
    }

    /// The lowercase name of what `spot` stands for (type-ahead).
    pub(super) fn library_lower(&self, spot: Spot) -> Option<&str> {
        if let Some(item) = self.library_item(spot) {
            return Some(self.core.listing.lower(item as usize));
        }
        let Spot::Book(s, k) = spot else { return None };
        let read = self.library_shelf(s).filter(|_| s > 0)?;
        Some(read.shelf.listing.lower(*read.shown.get(k as usize)? as usize))
    }

    /// Whether `spot` is selected.
    pub(super) fn library_selected(&self, spot: Spot) -> bool {
        if let Some(item) = self.library_item(spot) {
            return self.core.sel.is_selected(item);
        }
        let Some((folder, i)) = self.library_deep_of(spot) else { return false };
        let read = self.library_shelf(spot.shelf());
        read.is_some_and(|r| self.core.deep.contains(&folder, r.shelf.listing.os_name(i as usize)))
    }

    /// Selects (`on`) or deselects `spot`.
    fn library_set(&mut self, spot: Spot, on: bool) {
        if let Some(item) = self.library_item(spot) {
            self.core.sel.set(item, on);
            if on {
                self.core.sel.cursor = Some(item);
                self.views.library.seen_cursor = self.core.sel.cursor;
            }
            return;
        }
        let Some((folder, i)) = self.library_deep_of(spot) else { return };
        let Some(shelf) = self.library_shelf(spot.shelf()).map(|r| r.shelf.clone()) else { return };
        let it = shelf.listing.item(i as usize);
        let item = DeepItem { dir: it.is_dir(), size: it.size };
        self.core.deep.set(&folder, shelf.listing.os_name(i as usize), item, on);
    }

    /// Selects `spot` and puts the keyboard on it: alone, or (`toggle`, Ctrl) added or removed, or (`extend`,
    /// Shift) the volumes from the last clicked one on, in the bookcase's order (on the shelves between those
    /// standing on their boards; an unread shelf has none yet).
    pub(super) fn library_select(&mut self, spot: Spot, toggle: bool, extend: bool) {
        self.views.library.cursor = Some(spot);
        let anchor = self.library_anchor().filter(|_| extend);
        if let (Some(Spot::Book(s0, k0)), Spot::Book(s1, k1)) = (anchor, spot) {
            if !toggle {
                self.library_clear_selection();
            }
            let ((sa, ka), (sb, kb)) = if (s0, k0) <= (s1, k1) { ((s0, k0), (s1, k1)) } else { ((s1, k1), (s0, k0)) };
            for s in sa..=sb {
                let from = if s == sa { ka } else { 0 };
                let to = if s == sb { kb + 1 } else { self.library_placed(s) as u32 };
                for k in from..to {
                    self.library_set(Spot::Book(s, k), true);
                }
            }
            return;
        }
        self.views.library.anchor = self.library_path(spot).map(|(path, _)| (spot, path));
        if toggle {
            let on = !self.library_selected(spot);
            return self.library_set(spot, on);
        }
        if extend {
            return self.library_set(spot, true);
        }
        self.library_clear_selection();
        self.library_set(spot, true);
    }

    /// The volume a Shift click extends from, while it still shows what was clicked.
    fn library_anchor(&self) -> Option<Spot> {
        let (spot, path) = self.views.library.anchor.as_ref()?;
        self.library_path(*spot).is_some_and(|(now, _)| now == *path).then_some(*spot)
    }

    /// Lets the list's selection and the books selected below the folder go.
    pub(super) fn library_clear_selection(&mut self) {
        self.core.sel.clear();
        self.core.deep.clear();
    }

    /// The keyboard follows the list's cursor where it moved without the view (type-ahead, select all).
    pub(super) fn library_follow_cursor(&mut self) {
        if self.core.sel.cursor == self.views.library.seen_cursor {
            return;
        }
        self.views.library.seen_cursor = self.core.sel.cursor;
        let Some(item) = self.core.sel.cursor else { return };
        let lib = &*self.views.library;
        let spot = match lib.files.iter().position(|&i| i == item) {
            Some(k) => Some(Spot::Book(0, k as u32)),
            None => lib.dirs.iter().position(|&i| i == item).map(|s| Spot::Plate(s as u32 + 1)),
        };
        if spot.is_some() {
            self.views.library.cursor = spot;
            self.views.library.reveal = true;
        }
    }

    /// A double click (or Enter) on `spot`: a folder (a plate, a box, the end piece's shelf) is browsed into, a
    /// file opens.
    pub(super) fn library_open(&mut self, spot: Spot, cx: &mut Context<Self>) {
        let Some((path, dir)) = self.library_path(spot) else { return };
        if matches!(spot, Spot::Plate(0)) {
            return;
        }
        if dir {
            return self.navigate(path, cx);
        }
        self.library_select(spot, false, false);
        self.open_selected(cx);
    }

    /// A middle click on a folder's piece opens it in a new tab.
    pub(super) fn library_open_in_new_tab(&mut self, spot: Spot, cx: &mut Context<Self>) {
        if let Some((path, true)) = self.library_path(spot).filter(|_| spot != Spot::Plate(0)) {
            cx.emit(ListEvent::OpenInNewTab(path));
        }
    }

    /// Where the context menu opens from the keyboard: below the keyboard's piece, else a selected one in view.
    pub(in crate::list) fn library_context_anchor(&self) -> Option<gpui::Point<gpui::Pixels>> {
        let lib = &*self.views.library;
        let rect = lib
            .cursor
            .and_then(|c| self.library_rect(c))
            .or_else(|| lib.hits.iter().find(|h| self.library_selected(h.spot)).map(|h| h.rect))?;
        let at = v2(rect.left() + 2.0, rect.bottom());
        lib.area.contains(at).then(|| at.to_point())
    }

    /// Where the rename field of list item `item` goes: over its plate or below its volume.
    pub(in crate::list) fn library_rename_rect(&self, item: u32) -> Option<Rect> {
        let hit = self.views.library.hits.iter().find(|h| self.library_item(h.spot) == Some(item))?;
        let (r, area) = (hit.rect, self.views.library.area);
        let h = m::LIST_ROW_HEIGHT - 4.0;
        let top = match hit.spot {
            Spot::Plate(_) => r.top() + ts::TEXT_PAD / 2.0,
            _ => r.bottom() + 2.0,
        };
        let left = r.left().min(area.right() - ts::RENAME_MIN).max(area.left());
        Some(Rect::from_min_size(v2(left, top), v2(ts::RENAME_MIN, h)))
    }

    /// The tooltip of `spot`: a volume's name, size and date; a plate's folder and how much its shelf holds; the end
    /// piece's count.
    pub(in crate::list) fn library_tip_text(&self) -> String {
        let Some((_, spot)) = self.views.library.tip else { return String::new() };
        let mut buf = String::new();
        match spot {
            Spot::Book(..) => {
                let Some((path, dir)) = self.library_path(spot) else { return String::new() };
                let mut text = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let (size, modified) = match self.library_item(spot) {
                    Some(item) => {
                        let it = self.core.listing.item(item as usize);
                        (it.size, it.modified)
                    }
                    None => {
                        self.library_deep_of(spot).zip(self.library_shelf(spot.shelf())).map_or((0, 0), |(d, r)| {
                            let it = r.shelf.listing.item(d.1 as usize);
                            (it.size, it.modified)
                        })
                    }
                };
                if !dir {
                    size_human(size, &mut buf);
                    text.push_str("  ·  ");
                    text.push_str(&buf);
                }
                if modified != 0 {
                    buf.clear();
                    let now = filemar_core::dir_reader::unix_secs(std::time::SystemTime::now());
                    filemar_core::datetime::current().write(modified, now, &mut buf);
                    text.push_str("  ·  ");
                    text.push_str(&buf);
                }
                text
            }
            Spot::Plate(s) => {
                let name = self.library_shelf_path(s).and_then(|p| p.file_name().map(|n| n.to_os_string()));
                let mut text = name.map_or_else(
                    || self.core.folder.to_string_lossy().into_owned(),
                    |n| n.to_string_lossy().into_owned(),
                );
                if let Some(n) = self.library_shelf_count(s) {
                    super::super::format::thousands(n as u64, &mut buf);
                    text.push_str("  ·  ");
                    text.push_str(&filemar_core::tn!("common.items", n, buf));
                }
                if let Some(error) = self.library_shelf_error(s) {
                    text.push_str("  ·  ");
                    text.push_str(error);
                }
                text
            }
            Spot::More(s) => {
                let n = self.library_more(s);
                super::super::format::thousands(n as u64, &mut buf);
                filemar_core::tn!("library.more_items", n, buf)
            }
        }
    }

    /// Why subfolder shelf `s` could not be read.
    fn library_shelf_error(&self, s: u32) -> Option<&str> {
        let &item = self.views.library.dirs.get((s as usize).checked_sub(1)?)?;
        match self.views.library.shelves.get(self.core.listing.os_name(item as usize))? {
            super::ShelfState::Failed { error, .. } => Some(error),
            _ => None,
        }
    }

    /// How many items shelf `s` holds (a subfolder's only once read).
    pub(super) fn library_shelf_count(&self, s: u32) -> Option<usize> {
        if s == 0 {
            return Some(self.views.library.files.len());
        }
        self.library_shelf(s).map(|r| r.shown.len())
    }

    /// How many volumes of shelf `s` its end piece stands for.
    pub(super) fn library_more(&self, s: u32) -> usize {
        let placed = self.views.library.hits.iter().filter(|h| matches!(h.spot, Spot::Book(t, _) if t == s)).count();
        self.library_shelf_count(s).unwrap_or(0).saturating_sub(placed)
    }

    /// The folder a drop at `p` goes into: a box's or a folder plate's folder, else the shelf's under the pointer,
    /// else the shown folder; `None` refuses a folder dropped onto itself or into a folder below it.
    pub(in crate::list) fn library_drop_target(&mut self, p: V2, dragged: &[PathBuf]) -> Option<PathBuf> {
        let spot = self.library_spot(p);
        let target = match spot {
            Some(s @ Spot::Book(..)) if self.library_path(s).is_some_and(|(_, dir)| dir) => s,
            Some(s) => Spot::Plate(s.shelf()),
            None => Spot::Plate(self.library_board_at(p).map_or(0, |b| self.library_board(b).shelf)),
        };
        let path = self.library_path(target).map_or_else(|| self.core.folder.clone(), |(p, _)| p);
        if dragged.iter().any(|d| path.starts_with(d)) {
            self.views.library.drop = None;
            return None;
        }
        self.views.library.drop = Some(target);
        Some(path)
    }

    /// The drag left: no shelf lights up; returns whether one did.
    pub(in crate::list) fn library_forget_drop(&mut self) -> bool {
        self.views.library.drop.take().is_some()
    }

    /// What a drag is over, as a key (the drop highlight changed when it changes).
    pub(in crate::list) fn library_drop_spot(&self) -> Option<u64> {
        self.views.library.drop.map(Spot::key)
    }
}

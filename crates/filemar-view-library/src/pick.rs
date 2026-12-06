//! What a piece stands for and what is selected. A volume of the first shelf and a subfolder's plate are the
//! list's own items, selected as in every view. A volume of a subfolder's shelf (a book or a box) is selected below
//! the folder, together with the list's own: every command, the clipboard and a drag take both.
//! A click selects one piece (Ctrl toggles, Shift the volumes from the last clicked one on, across the shelves
//! between as they stand on their boards). Also
//! opening a piece, the tooltips, where the context menu opens from the keyboard, the rename field and the folder a
//! drop goes into.

use super::Library;
use super::Spot;
use crate::theme as ts;
use filemar_fs::listing::ItemIx;
use filemar_fs::path::Item;
use filemar_fs::path::ItemPath;
use filemar_fs::path::Place;
use filemar_fs::time::Timestamp;
use filemar_ui_base::format::size_human;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::theme::metrics as m;
use filemar_view::deep::DeepItem;
use filemar_view::view_cx::ViewEvent;
use filemar_view::view_cx::{ListRequest, ViewMut, ViewRead};
use filemar_view::view_parts::DropView;
use std::path::PathBuf;

impl Library {
    /// The list item `spot` stands for: a volume of the first shelf, a subfolder's plate.
    pub(crate) fn item(&self, vcx: &ViewRead<'_>, spot: Spot) -> Option<ItemIx> {
        let sh = self.shelved(vcx)?;
        match spot {
            Spot::Book(0, k) => sh.files.get(k as usize).copied(),
            Spot::Plate(s) if s > 0 => sh.dirs.get(s as usize - 1).copied(),
            _ => None,
        }
    }

    /// The shelf's folder and the item (in the shelf's listing) of a volume on a subfolder's shelf.
    fn deep_of(&self, vcx: &ViewRead<'_>, spot: Spot) -> Option<(PathBuf, ItemIx)> {
        let Spot::Book(s, k) = spot else { return None };
        if s == 0 {
            return None;
        }
        let read = self.shelf(vcx, s)?;
        Some((self.shelf_path(vcx, s)?, *read.shown().get(k as usize)?))
    }

    /// What `spot` stands for (the end piece: its shelf's folder).
    pub(crate) fn path(&self, vcx: &ViewRead<'_>, spot: Spot) -> Option<Item> {
        if let Some(item) = self.item(vcx, spot) {
            return Some(Item::new(vcx.item_location(item)?.to_path_buf(), vcx.core.listing().item(item).kind()));
        }
        match spot {
            Spot::Plate(s) | Spot::More(s) => Some(Item::folder(self.shelf_path(vcx, s)?)),
            Spot::Book(s, _) => {
                let (folder, i) = self.deep_of(vcx, spot)?;
                let listing = &self.shelf(vcx, s)?.shelf().listing;
                Some(Item::new(folder.join(listing.os_name(i)), listing.item(i).kind()))
            }
        }
    }

    /// The place a folder `spot` opens as: a list item's, else the one its path below the shown place names.
    fn place(&self, vcx: &ViewRead<'_>, spot: Spot) -> Option<Place> {
        match self.item(vcx, spot) {
            Some(item) => vcx.item_place(item),
            None => vcx.place_at(&self.path(vcx, spot)?.path),
        }
    }

    /// The lowercase name of what `spot` stands for (type-ahead).
    pub(crate) fn lower<'a>(&'a self, vcx: &'a ViewRead<'_>, spot: Spot) -> Option<&'a str> {
        if let Some(item) = self.item(vcx, spot) {
            return Some(vcx.core.listing().lower(item));
        }
        let Spot::Book(s, k) = spot else { return None };
        let read = self.shelf(vcx, s).filter(|_| s > 0)?;
        Some(read.shelf().listing.lower(*read.shown().get(k as usize)?))
    }

    /// Whether `spot` is selected.
    pub(crate) fn selected(&self, vcx: &ViewRead<'_>, spot: Spot) -> bool {
        if let Some(item) = self.item(vcx, spot) {
            return vcx.core.sel().is_selected(item);
        }
        let Some((folder, i)) = self.deep_of(vcx, spot) else { return false };
        let read = self.shelf(vcx, spot.shelf());
        read.is_some_and(|r| vcx.core.deep().contains(&folder, r.shelf().listing.os_name(i)))
    }

    /// Selects (`on`) or deselects `spot`.
    fn set(&mut self, vcx: &mut ViewMut<'_>, spot: Spot, on: bool) {
        if let Some(item) = self.item(&vcx.read(), spot) {
            vcx.core.sel_mut().set(item, on);
            if on {
                vcx.core.sel_mut().set_cursor(Some(item));
                self.picks.mark_seen(vcx.core.sel().cursor());
            }
            return;
        }
        let Some((folder, i)) = self.deep_of(&vcx.read(), spot) else { return };
        let Some(shelf) = self.shelf(&vcx.read(), spot.shelf()).map(|r| r.shelf().clone()) else { return };
        let name = shelf.listing.os_name(i);
        if on {
            let it = shelf.listing.item(i);
            vcx.core.deep_mut().select(&folder, name, DeepItem { kind: it.kind(), size: it.size });
        } else {
            vcx.core.deep_mut().deselect(&folder, name);
        }
    }

    /// Selects `spot` and puts the keyboard on it: alone, or (`toggle`, Ctrl) added or removed, or (`extend`,
    /// Shift) the volumes from the last clicked one on, in the bookcase's order (on the shelves between those
    /// standing on their boards; an unread shelf has none yet).
    pub(crate) fn select(&mut self, vcx: &mut ViewMut<'_>, spot: Spot, toggle: bool, extend: bool) {
        if self.shelved(&vcx.read()).is_none() {
            return;
        }
        self.picks.set_cursor(Some(spot));
        let anchor = self.anchor(&vcx.read()).filter(|_| extend);
        if let (Some(Spot::Book(s0, k0)), Spot::Book(s1, k1)) = (anchor, spot) {
            if !toggle {
                self.clear_selection(vcx);
            }
            let ((sa, ka), (sb, kb)) = if (s0, k0) <= (s1, k1) { ((s0, k0), (s1, k1)) } else { ((s1, k1), (s0, k0)) };
            for s in sa..=sb {
                let from = if s == sa { ka } else { 0 };
                let to = if s == sb { kb + 1 } else { self.placed(&vcx.read(), s) as u32 };
                for k in from..to {
                    self.set(vcx, Spot::Book(s, k), true);
                }
            }
            return;
        }
        self.picks.set_anchor(self.path(&vcx.read(), spot).map(|item| (spot, item.path)));
        if toggle {
            let on = !self.selected(&vcx.read(), spot);
            return self.set(vcx, spot, on);
        }
        if extend {
            return self.set(vcx, spot, true);
        }
        self.clear_selection(vcx);
        self.set(vcx, spot, true);
    }

    /// The volume a Shift click extends from, while it still shows what was clicked.
    fn anchor(&self, vcx: &ViewRead<'_>) -> Option<Spot> {
        let (spot, path) = self.picks.anchor()?;
        self.path(vcx, *spot).is_some_and(|now| now.path == *path).then_some(*spot)
    }

    /// Lets the list's selection and the books selected below the folder go.
    pub(crate) fn clear_selection(&mut self, vcx: &mut ViewMut<'_>) {
        vcx.core.sel_mut().clear();
        vcx.core.deep_mut().clear();
    }

    /// The keyboard follows the list's cursor where it moved without the view (type-ahead, select all).
    pub(crate) fn follow_cursor(&mut self, vcx: &mut ViewMut<'_>) {
        if !self.picks.follow(vcx.core.sel().cursor()) {
            return;
        }
        let Some(item) = vcx.core.sel().cursor() else { return };
        let Some(sh) = self.shelved(&vcx.read()) else { return };
        let spot = match sh.files.iter().position(|&i| i == item) {
            Some(k) => Some(Spot::Book(0, k as u32)),
            None => sh.dirs.iter().position(|&i| i == item).map(|s| Spot::Plate(s as u32 + 1)),
        };
        if spot.is_some() {
            self.picks.set_cursor(spot);
            self.reveal = true;
        }
    }

    /// A double click (or Enter) on `spot`: a folder (a plate, a box, the end piece's shelf) is browsed into, a
    /// file opens.
    pub(crate) fn open(&mut self, vcx: &mut ViewMut<'_>, spot: Spot) {
        let Some(item) = self.path(&vcx.read(), spot) else { return };
        if matches!(spot, Spot::Plate(0)) {
            return;
        }
        if item.is_folder() {
            if let Some(place) = self.place(&vcx.read(), spot) {
                vcx.request(ListRequest::Navigate { place, reselect: None });
            }
            return;
        }
        self.select(vcx, spot, false, false);
        vcx.request(ListRequest::OpenSelected);
    }

    /// A middle click on a folder's piece opens it in a new tab.
    pub(crate) fn open_in_new_tab(&mut self, vcx: &mut ViewMut<'_>, spot: Spot) {
        let folder = self.path(&vcx.read(), spot).is_some_and(|i| i.is_folder() && spot != Spot::Plate(0));
        if let Some(place) = self.place(&vcx.read(), spot).filter(|_| folder) {
            vcx.emit(ViewEvent::OpenInNewTab(place));
        }
    }

    /// Where the context menu opens from the keyboard: below the keyboard's piece, else a selected one in view.
    pub(crate) fn menu_anchor(&self, vcx: &ViewRead<'_>) -> Option<gpui::Point<gpui::Pixels>> {
        let rect = self
            .picks
            .cursor()
            .and_then(|c| self.rect(c))
            .or_else(|| self.map.hits().iter().find(|h| self.selected(vcx, h.spot)).map(|h| h.rect))?;
        let at = v2(rect.left() + 2.0, rect.bottom());
        self.map.contains(at).then(|| at.to_point())
    }

    /// Where the rename field of list item `item` goes: over its plate or below its volume.
    pub(crate) fn field_rect(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<Rect> {
        let hit = self.map.hits().iter().find(|h| self.item(vcx, h.spot) == Some(item))?;
        let (r, area) = (hit.rect, self.map.area());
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
    pub(crate) fn tip_text(&self, vcx: &ViewRead<'_>) -> String {
        let Some((_, spot)) = self.hover.tip() else { return String::new() };
        let mut buf = String::new();
        match spot {
            Spot::Book(..) => {
                let Some(shown) = self.path(vcx, spot) else { return String::new() };
                let mut text = shown.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let (size, modified) = match self.item(vcx, spot) {
                    Some(item) => {
                        let it = vcx.core.listing().item(item);
                        (it.size, it.modified)
                    }
                    None => self.deep_of(vcx, spot).zip(self.shelf(vcx, spot.shelf())).map_or((0, None), |(d, r)| {
                        let it = r.shelf().listing.item(d.1);
                        (it.size, it.modified)
                    }),
                };
                if !shown.is_folder() {
                    size_human(size, &mut buf);
                    text.push_str("  ·  ");
                    text.push_str(&buf);
                }
                if modified.is_some() {
                    vcx.date_format().write(modified, Timestamp::now(), &mut buf);
                    text.push_str("  ·  ");
                    text.push_str(&buf);
                }
                text
            }
            Spot::Plate(s) => {
                let name = self.shelf_path(vcx, s).and_then(|p| p.file_name().map(|n| n.to_os_string()));
                let mut text = name.map_or_else(
                    || vcx.core.folder().to_string_lossy().into_owned(),
                    |n| n.to_string_lossy().into_owned(),
                );
                if let Some(n) = self.shelf_count(vcx, s) {
                    filemar_ui_base::format::thousands(n as u64, &mut buf);
                    text.push_str("  ·  ");
                    text.push_str(&filemar_i18n::tn!("common.items", n, buf));
                }
                if let Some(error) = self.shelf_error(vcx, s) {
                    text.push_str("  ·  ");
                    text.push_str(&error.to_string());
                }
                text
            }
            Spot::More(s) => {
                let n = self.more(vcx, s);
                filemar_ui_base::format::thousands(n as u64, &mut buf);
                filemar_i18n::tn!("library.more_items", n, buf)
            }
        }
    }

    /// Why subfolder shelf `s` could not be read.
    fn shelf_error(&self, vcx: &ViewRead<'_>, s: u32) -> Option<&super::ShelfError> {
        let &item = self.shelved(vcx)?.dirs.get((s as usize).checked_sub(1)?)?;
        match self.shelves.get(vcx.core.listing().os_name(item))? {
            super::ShelfState::Failed { error, .. } => Some(error),
            _ => None,
        }
    }

    /// How many items shelf `s` holds (a subfolder's only once read).
    pub(crate) fn shelf_count(&self, vcx: &ViewRead<'_>, s: u32) -> Option<usize> {
        if s == 0 {
            return self.shelved(vcx).map(|sh| sh.files.len());
        }
        self.shelf(vcx, s).map(|r| r.shown().len())
    }

    /// How many volumes of shelf `s` its end piece stands for.
    pub(crate) fn more(&self, vcx: &ViewRead<'_>, s: u32) -> usize {
        let placed = self.map.hits().iter().filter(|h| matches!(h.spot, Spot::Book(t, _) if t == s)).count();
        self.shelf_count(vcx, s).unwrap_or(0).saturating_sub(placed)
    }
}

impl DropView for Library {
    type Key = u64;

    /// The folder a drop at `p` goes into: a box's or a folder plate's folder, else the shelf's under the pointer,
    /// else the shown folder; `None` refuses a folder dropped onto itself or into a folder below it.
    fn drop_target(&mut self, vcx: &mut ViewMut<'_>, p: V2, dragged: &[ItemPath]) -> Option<Place> {
        let spot = self.spot(p);
        let target = match spot {
            Some(s @ Spot::Book(..)) if self.path(&vcx.read(), s).is_some_and(|i| i.is_folder()) => s,
            Some(s) => Spot::Plate(s.shelf()),
            None => Spot::Plate(self.board_at(p).map_or(0, |b| self.board(b).shelf)),
        };
        let place = self.place(&vcx.read(), target).or_else(|| vcx.core.place().cloned())?;
        if filemar_view::view_parts::into_itself(&place, dragged) {
            self.drops.set_drop(None);
            return None;
        }
        self.drops.set_drop(Some(target));
        Some(place)
    }

    /// The drag left: no shelf lights up; returns whether one did.
    fn forget_drop(&mut self) -> bool {
        self.drops.take_drop()
    }

    fn drop_key(&self) -> Option<u64> {
        self.drops.drop().map(Spot::key)
    }
}

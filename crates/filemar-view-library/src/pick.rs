//! What a piece stands for and what is selected. A volume of the first shelf and a subfolder's plate are the
//! list's own items, selected as in every view. A volume of a subfolder's shelf (a book or a box) is selected below
//! the folder, together with the list's own: every command, the clipboard and a drag take both.
//! A click selects one piece (Ctrl toggles, Shift the volumes from the last clicked one on, across the shelves
//! between as they stand on their boards). Also
//! opening a piece, the tooltips, where the context menu opens from the keyboard, the rename field and the folder a
//! drop goes into.

use super::Library;
use crate::model::{Shelf, SubShelf};
use crate::spot::{Shown, Spot};
use crate::theme as ts;
use filemar_fs::listing::{FileItem, ItemIx, Listing};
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
use std::ffi::OsStr;
use std::path::PathBuf;

/// A volume on a subfolder's shelf: the shelf's folder, its listing and the volume's item in it.
struct SubBook<'a> {
    folder: PathBuf,
    listing: &'a Listing,
    item: ItemIx,
}

impl SubBook<'_> {
    fn name(&self) -> &OsStr {
        self.listing.os_name(self.item)
    }

    fn file(&self) -> &FileItem {
        self.listing.item(self.item)
    }
}

impl Library {
    /// The list item `spot` stands for: a volume of the first shelf, a subfolder's plate.
    pub(crate) fn item(&self, vcx: &ViewRead<'_>, spot: Spot) -> Option<ItemIx> {
        let sh = self.shelved(vcx)?;
        match spot {
            Spot::Book(Shelf::Own, k) => sh.files.get(k as usize).copied(),
            Spot::Plate(Shelf::Sub(s)) => sh.dir(s),
            Spot::Book(Shelf::Sub(_), _) | Spot::Plate(Shelf::Own) | Spot::More(_) => None,
        }
    }

    /// The volume on a subfolder's shelf `spot` stands for.
    fn sub_book(&self, vcx: &ViewRead<'_>, spot: Spot) -> Option<SubBook<'_>> {
        let Spot::Book(Shelf::Sub(s), k) = spot else { return None };
        let read = self.shelf(vcx, s)?;
        let item = *read.shown().get(k as usize)?;
        Some(SubBook { folder: self.shelf_path(vcx, Shelf::Sub(s))?, listing: &read.shelf().listing, item })
    }

    /// What `spot` stands for (the end piece: its shelf's folder).
    pub(crate) fn path(&self, vcx: &ViewRead<'_>, spot: Spot) -> Option<Item> {
        if let Some(item) = self.item(vcx, spot) {
            return Some(Item::new(vcx.item_location(item)?.to_path_buf(), vcx.core.listing().item(item).kind()));
        }
        match spot {
            Spot::Plate(_) | Spot::More(_) => Some(Item::folder(self.shelf_path(vcx, spot.shelf())?)),
            Spot::Book(..) => {
                let book = self.sub_book(vcx, spot)?;
                Some(Item::new(book.folder.join(book.name()), book.file().kind()))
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
        let Spot::Book(Shelf::Sub(s), k) = spot else { return None };
        let read = self.shelf(vcx, s)?;
        Some(read.shelf().listing.lower(*read.shown().get(k as usize)?))
    }

    /// Whether `spot` is selected.
    pub(crate) fn selected(&self, vcx: &ViewRead<'_>, spot: Spot) -> bool {
        if let Some(item) = self.item(vcx, spot) {
            return vcx.core.sel().is_selected(item);
        }
        self.sub_book(vcx, spot).is_some_and(|book| vcx.core.deep().contains(&book.folder, book.name()))
    }

    /// Selects (`on`) or deselects `spot`.
    fn set(&mut self, vcx: &mut ViewMut<'_>, spot: Spot, on: bool) {
        if let Some(item) = self.item(&vcx.read(), spot) {
            vcx.core.select().set(item, on);
            if on {
                vcx.core.select().set_cursor(Some(item));
                self.picks.mark_seen(vcx.core.sel().cursor());
            }
            return;
        }
        let Some(book) = self.sub_book(&vcx.read(), spot) else { return };
        if on {
            let it = book.file();
            vcx.core.deep_mut().select(&book.folder, book.name(), DeepItem { kind: it.kind(), size: it.size });
        } else {
            vcx.core.deep_mut().deselect(&book.folder, book.name());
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
            let mut s = sa;
            loop {
                let from = if s == sa { ka } else { 0 };
                let to = if s == sb { kb + 1 } else { self.placed(&vcx.read(), s) as u32 };
                for k in from..to {
                    self.set(vcx, Spot::Book(s, k), true);
                }
                if s == sb {
                    break;
                }
                s = s.below();
            }
            return;
        }
        self.picks.set_anchor(self.shown_at(&vcx.read(), spot));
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
        let anchor = self.picks.anchor()?;
        self.still_shown(vcx, anchor).then_some(anchor.spot)
    }

    /// `spot` with the path it shows now, to remember it.
    pub(crate) fn shown_at(&self, vcx: &ViewRead<'_>, spot: Spot) -> Option<Shown> {
        self.path(vcx, spot).map(|item| Shown { spot, path: item.path })
    }

    /// Whether the remembered spot still shows the path it showed.
    pub(crate) fn still_shown(&self, vcx: &ViewRead<'_>, shown: &Shown) -> bool {
        self.path(vcx, shown.spot).is_some_and(|now| now.path == shown.path)
    }

    /// Lets the list's selection and the books selected below the folder go.
    pub(crate) fn clear_selection(&mut self, vcx: &mut ViewMut<'_>) {
        vcx.core.select().clear();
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
            Some(k) => Some(Spot::Book(Shelf::Own, k as u32)),
            None => {
                let dir = sh.dirs.iter().position(|&i| i == item);
                dir.map(|s| Spot::Plate(Shelf::Sub(SubShelf::new(s))))
            }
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
        if spot == Spot::OWN_PLATE {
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
        let folder = self.path(&vcx.read(), spot).is_some_and(|i| i.is_folder() && spot != Spot::OWN_PLATE);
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

    /// Where the selected pieces in view are drawn.
    pub(crate) fn chosen_pieces(&self, vcx: &ViewRead<'_>) -> Vec<Rect> {
        let chosen = self.map.hits().iter().filter(|h| self.selected(vcx, h.spot));
        chosen.map(|h| h.rect.intersect(self.map.area())).collect()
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
                    None => self.sub_book(vcx, spot).map_or((0, None), |book| (book.file().size, book.file().modified)),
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
            Spot::Plate(shelf) => {
                let name = self.shelf_path(vcx, shelf).and_then(|p| p.file_name().map(|n| n.to_os_string()));
                let mut text = name.map_or_else(
                    || vcx.core.folder().to_string_lossy().into_owned(),
                    |n| n.to_string_lossy().into_owned(),
                );
                if let Some(n) = self.shelf_count(vcx, shelf) {
                    filemar_ui_base::format::thousands(n as u64, &mut buf);
                    text.push_str("  ·  ");
                    text.push_str(&filemar_i18n::tn!("common.items", n, buf));
                }
                if let Some(error) = shelf.sub().and_then(|s| self.shelf_error(vcx, s)) {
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
    fn shelf_error(&self, vcx: &ViewRead<'_>, s: SubShelf) -> Option<&super::ShelfError> {
        let item = self.shelved(vcx)?.dir(s)?;
        match self.shelves.get(vcx.core.listing().os_name(item))? {
            super::ShelfState::Failed { error, .. } => Some(error),
            _ => None,
        }
    }

    /// How many items `shelf` holds (a subfolder's only once read).
    pub(crate) fn shelf_count(&self, vcx: &ViewRead<'_>, shelf: Shelf) -> Option<usize> {
        match shelf {
            Shelf::Own => self.shelved(vcx).map(|sh| sh.files.len()),
            Shelf::Sub(s) => self.shelf(vcx, s).map(|r| r.shown().len()),
        }
    }

    /// How many volumes of shelf `s` its end piece stands for.
    pub(crate) fn more(&self, vcx: &ViewRead<'_>, s: SubShelf) -> usize {
        let shelf = Shelf::Sub(s);
        let placed = self.map.hits().iter().filter(|h| matches!(h.spot, Spot::Book(t, _) if t == shelf)).count();
        self.shelf_count(vcx, shelf).unwrap_or(0).saturating_sub(placed)
    }
}

impl DropView for Library {
    type Key = Spot;

    /// The folder a drop at `p` goes into: a box's or a folder plate's folder, else the shelf's under the pointer,
    /// else the shown folder; `None` refuses a folder dropped onto itself or into a folder below it.
    fn drop_target(&mut self, vcx: &mut ViewMut<'_>, p: V2, dragged: &[ItemPath]) -> Option<Place> {
        let spot = self.spot(p);
        let target = match spot {
            Some(s @ Spot::Book(..)) if self.path(&vcx.read(), s).is_some_and(|i| i.is_folder()) => s,
            Some(s) => Spot::Plate(s.shelf()),
            None => Spot::Plate(self.board_at(p).map_or(Shelf::Own, |b| self.board(b).shelf())),
        };
        let place = self.place(&vcx.read(), target).or_else(|| vcx.core.place().cloned())?;
        if filemar_view::view_parts::into_itself(&place, dragged, vcx.host().path_case()) {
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

    fn drop_key(&self) -> Option<Spot> {
        self.drops.drop()
    }
}

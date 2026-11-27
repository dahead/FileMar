//! Where everything stands. The bookcase is a column of boards of one height: first the boards of the folder's own
//! items (their volumes broken into rows of the shelf's width, [`core rows`](filemar_core::library::rows)), then
//! one board per subfolder. A board's name plate stands left of its volumes (only on a shelf's first board); a
//! subfolder's board holds as many volumes as one width takes and an end piece for the rest
//! ([`fill`](filemar_core::library::fill)). Only the boards in view are laid out, each frame.

use super::super::FileList;
use super::super::geom::{Rect, v2};
use super::{Hit, Spot};
use crate::theme::library as ts;
use filemar_core::library::{Volume, fill, rows};

/// A board's place: its shelf and (the first shelf) its row.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Board {
    pub shelf: u32,
    pub row: u32,
}

impl FileList {
    /// Breaks the first shelf's volumes into rows for the width of the area (only when the items or the width
    /// changed).
    pub(super) fn library_rows(&mut self) {
        let lib = &mut *self.views.library;
        let room = (lib.area.width() - ts::PLATE_W - 2.0 * ts::MARGIN).max(ts::BOX_W);
        let key = (lib.items_key.unwrap_or_default(), room.to_bits());
        if lib.rows_key == Some(key) {
            return;
        }
        lib.rows_key = Some(key);
        let listing = &self.core.listing;
        let widths = lib.files.iter().zip(&lib.volumes).map(|(&i, &v)| ts::width(v, listing.item(i as usize).size));
        rows(widths, room, ts::GAP, &mut lib.rows);
    }

    /// The boards: the first shelf's rows, then one per subfolder.
    pub(super) fn library_board_count(&self) -> u32 {
        (self.views.library.rows.len() + self.views.library.dirs.len()) as u32
    }

    pub(super) fn library_board(&self, b: u32) -> Board {
        let rows0 = self.views.library.rows.len() as u32;
        if b < rows0 { Board { shelf: 0, row: b } } else { Board { shelf: b - rows0 + 1, row: 0 } }
    }

    /// The board a volume, plate or end piece stands on.
    pub(super) fn library_board_of(&self, spot: Spot) -> u32 {
        let rows0 = self.views.library.rows.len() as u32;
        match spot {
            Spot::Book(0, k) => self.views.library.rows.partition_point(|&start| start <= k).saturating_sub(1) as u32,
            Spot::Plate(0) | Spot::More(0) => 0,
            Spot::Book(s, _) | Spot::Plate(s) | Spot::More(s) => rows0 + s - 1,
        }
    }

    /// Top edge of board `b` in window coordinates.
    pub(super) fn library_board_top(&self, b: u32) -> f32 {
        let lib = &*self.views.library;
        lib.area.top() + ts::MARGIN - lib.scroll + b as f32 * ts::SHELF_H
    }

    /// The whole bookcase's height.
    pub(super) fn library_height(&self) -> f32 {
        self.library_board_count() as f32 * ts::SHELF_H + 2.0 * ts::MARGIN
    }

    /// Keeps the scroll offset inside the bookcase; with `reveal`, scrolls the keyboard's board into view.
    pub(super) fn library_clamp_scroll(&mut self) {
        if std::mem::take(&mut self.views.library.reveal)
            && let Some(spot) = self.views.library.cursor
        {
            let top = self.library_board_top(self.library_board_of(spot));
            let area = self.views.library.area;
            if top < area.top() {
                self.views.library.scroll -= area.top() - top;
            } else if top + ts::SHELF_H > area.bottom() {
                self.views.library.scroll += top + ts::SHELF_H - area.bottom();
            }
        }
        let max = (self.library_height() - self.views.library.area.height()).max(0.0);
        self.views.library.scroll = self.views.library.scroll.clamp(0.0, max);
    }

    /// The boards in view (board, top edge) and every piece on them, for this frame.
    pub(super) fn library_layout(&mut self) {
        let (mut boards, mut hits) =
            (std::mem::take(&mut self.views.library.boards), std::mem::take(&mut self.views.library.hits));
        boards.clear();
        hits.clear();
        let area = self.views.library.area;
        let count = self.library_board_count();
        let first = ((self.views.library.scroll - ts::MARGIN) / ts::SHELF_H).floor().max(0.0) as u32;
        for b in first..count {
            let top = self.library_board_top(b);
            if top > area.bottom() {
                break;
            }
            boards.push((b, top));
            self.library_pieces(b, &mut hits);
        }
        (self.views.library.boards, self.views.library.hits) = (boards, hits);
    }

    /// The pieces of board `b` (its plate, volumes and end piece), added to `out` in their order.
    pub(super) fn library_pieces(&self, b: u32, out: &mut Vec<Hit>) {
        let lib = &*self.views.library;
        let board = self.library_board(b);
        let top = self.library_board_top(b);
        let base = top + ts::SHELF_H - ts::BOARD;
        let tallest = ts::SHELF_H - ts::BOARD - ts::HEADROOM;
        let left = lib.area.left() + ts::MARGIN;
        if board.row == 0 {
            let plate_top = base - tallest / 2.0 - ts::PLATE_H / 2.0;
            let rect = Rect::from_min_size(v2(left, plate_top), v2(ts::PLATE_W - ts::PLATE_PAD, ts::PLATE_H));
            out.push(Hit { rect, spot: Spot::Plate(board.shelf) });
        }
        let start = left + ts::PLATE_W;
        let mut x = start;
        let mut place = |out: &mut Vec<Hit>, k: u32, volume: Volume, width: f32, shade: f32| {
            let h = tallest * ts::height(volume, shade);
            let rect = Rect::from_min_size(v2(x, base - h), v2(width, h));
            out.push(Hit { rect, spot: Spot::Book(board.shelf, k) });
            x += width + ts::GAP;
        };
        if board.shelf == 0 {
            let from = lib.rows[board.row as usize] as usize;
            let to = lib.rows.get(board.row as usize + 1).map_or(lib.files.len(), |&t| t as usize);
            for k in from..to {
                let item = lib.files[k] as usize;
                let v = lib.volumes[k];
                place(
                    out,
                    k as u32,
                    v,
                    ts::width(v, self.core.listing.item(item).size),
                    shade_of(self.core.listing.name(item)),
                );
            }
            return;
        }
        let Some(read) = self.library_shelf(board.shelf) else { return };
        let listing = &read.shelf.listing;
        let width = |i: u32| ts::width(read.shelf.volumes[i as usize], listing.item(i as usize).size);
        let n = self.library_placed(board.shelf);
        for (k, &i) in read.shown[..n].iter().enumerate() {
            let shade = shade_of(listing.name(i as usize));
            place(out, k as u32, read.shelf.volumes[i as usize], width(i), shade);
        }
        if n < read.shown.len() {
            let h = tallest * ts::height(Volume::Paperback, 1.0);
            let rect = Rect::from_min_size(v2(x, base - h), v2(ts::MORE_W, h));
            out.push(Hit { rect, spot: Spot::More(board.shelf) });
        }
    }

    /// How many volumes of shelf `s` stand on its boards: all of the first shelf's, as many of a read subfolder's
    /// as fit one board beside its plate and end piece, none of an unread one's.
    pub(super) fn library_placed(&self, s: u32) -> usize {
        if s == 0 {
            return self.views.library.files.len();
        }
        let Some(read) = self.library_shelf(s) else { return 0 };
        let room =
            self.views.library.area.right() - ts::MARGIN - (self.views.library.area.left() + ts::MARGIN + ts::PLATE_W);
        let listing = &read.shelf.listing;
        let width = |i: u32| ts::width(read.shelf.volumes[i as usize], listing.item(i as usize).size);
        fill(read.shown.iter().map(|&i| width(i)), room, ts::GAP, ts::MORE_W)
    }

    /// The piece at the window point `p` in the last frame.
    pub(super) fn library_spot(&self, p: super::super::geom::V2) -> Option<Spot> {
        if !self.views.library.area.contains(p) {
            return None;
        }
        self.views.library.hits.iter().rev().find(|h| h.rect.contains(p)).map(|h| h.spot)
    }

    /// The rectangle of `spot` in the last frame.
    pub(super) fn library_rect(&self, spot: Spot) -> Option<Rect> {
        self.views.library.hits.iter().find(|h| h.spot == spot).map(|h| h.rect)
    }

    /// The board under the window point `p` in the last frame.
    pub(super) fn library_board_at(&self, p: super::super::geom::V2) -> Option<u32> {
        let lib = &*self.views.library;
        let inside = lib.area.contains(p);
        lib.boards.iter().find(|&&(_, top)| inside && p.y >= top && p.y < top + ts::SHELF_H).map(|&(b, _)| b)
    }
}

/// A number from 0 to 1 that a name always gets (a book's shade and height vary with it).
pub(super) fn shade_of(name: &str) -> f32 {
    let h = name.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    (h >> 8) as f32 / (1u32 << 24) as f32
}

//! Where everything stands. The bookcase is a column of boards of one height: first the boards of the folder's own
//! items (their volumes broken into rows of the shelf's width, [`rows`](crate::model::rows)), then
//! one board per subfolder. A board's name plate stands left of its volumes (only on a shelf's first board); a
//! subfolder's board holds as many volumes as one width takes and an end piece for the rest
//! ([`fill`](crate::model::fill)). Only the boards in view are laid out, each frame.

use super::Library;
use super::RowsKey;
use crate::model::{Shelf, SubShelf, Volume, fill, rows};
use crate::spot::{Hit, Spot};
use crate::theme as ts;
use filemar_fs::listing::ItemIx;
use filemar_ui_base::geom::{Rect, v2};
use filemar_view::view_cx::{ViewMut, ViewRead};

/// A board's place: a row of the folder's own shelf, or a subfolder's shelf (one board).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Board {
    Own { row: u32 },
    Sub(SubShelf),
}

impl Board {
    pub(crate) fn shelf(self) -> Shelf {
        match self {
            Board::Own { .. } => Shelf::Own,
            Board::Sub(s) => Shelf::Sub(s),
        }
    }

    /// Whether it is its shelf's first board, the one with the name plate.
    fn starts_shelf(self) -> bool {
        matches!(self, Board::Own { row: 0 } | Board::Sub(_))
    }
}

/// A board in view in the last frame: its number in the bookcase and its top edge in window coordinates.
#[derive(Clone, Copy)]
pub(crate) struct BoardInView {
    pub(crate) board: u32,
    pub(crate) top: f32,
}

impl Library {
    /// Breaks the first shelf's volumes into rows for the width of the area (only when the items or the width
    /// changed).
    pub(crate) fn rows(&mut self, vcx: &mut ViewMut<'_>) {
        let room = (self.map.area().width() - ts::PLATE_W - 2.0 * ts::MARGIN).max(ts::BOX_W);
        let key = RowsKey { shelved: self.shelved.key(), content: vcx.core.content().version(), room };
        if self.rows_key == Some(key) {
            return;
        }
        self.rows_key = Some(key);
        let vcx = vcx.read();
        let shelved = self.shelved.get(self.shelved_key(&vcx));
        let (files, volumes) = shelved.map_or((&[][..], &[][..]), |sh| (&sh.files[..], &sh.volumes[..]));
        let listing = vcx.core.listing();
        let widths = files.iter().zip(volumes).map(|(&i, &v)| ts::width(v, listing.item(i).size));
        rows(widths, room, ts::GAP, &mut self.rows);
    }

    /// The boards: the first shelf's rows, then one per subfolder.
    pub(crate) fn board_count(&self) -> u32 {
        (self.rows.len() + self.dir_count) as u32
    }

    pub(crate) fn board(&self, b: u32) -> Board {
        let rows0 = self.rows.len() as u32;
        if b < rows0 { Board::Own { row: b } } else { Board::Sub(SubShelf::new((b - rows0) as usize)) }
    }

    /// The board a volume, plate or end piece stands on.
    pub(crate) fn board_of(&self, spot: Spot) -> u32 {
        let rows0 = self.rows.len() as u32;
        match spot {
            Spot::Book(Shelf::Own, k) => self.rows.partition_point(|&start| start <= k).saturating_sub(1) as u32,
            Spot::Plate(Shelf::Own) => 0,
            Spot::Book(Shelf::Sub(s), _) | Spot::Plate(Shelf::Sub(s)) | Spot::More(s) => rows0 + s.index() as u32,
        }
    }

    /// Top edge of board `b` in window coordinates.
    pub(crate) fn board_top(&self, b: u32) -> f32 {
        self.map.area().top() + ts::MARGIN - self.map.scroll() + b as f32 * ts::SHELF_H
    }

    /// The whole bookcase's height.
    pub(crate) fn height(&self) -> f32 {
        self.board_count() as f32 * ts::SHELF_H + 2.0 * ts::MARGIN
    }

    /// Keeps the scroll offset inside the bookcase; with `reveal`, scrolls the keyboard's board into view.
    pub(crate) fn clamp_scroll(&mut self) {
        if std::mem::take(&mut self.reveal)
            && let Some(spot) = self.picks.cursor()
        {
            let top = self.board_top(self.board_of(spot));
            let area = self.map.area();
            if top < area.top() {
                self.map.scroll_by(-(area.top() - top));
            } else if top + ts::SHELF_H > area.bottom() {
                self.map.scroll_by(top + ts::SHELF_H - area.bottom());
            }
        }
        let max = (self.height() - self.map.area().height()).max(0.0);
        self.map.clamp_scroll(max);
    }

    /// The boards in view and every piece on them, for this frame.
    pub(crate) fn layout(&mut self, vcx: &mut ViewMut<'_>) {
        let (mut boards, mut hits) = (std::mem::take(&mut self.boards), self.map.take_hits());
        boards.clear();
        hits.clear();
        let area = self.map.area();
        let count = self.board_count();
        let first = ((self.map.scroll() - ts::MARGIN) / ts::SHELF_H).floor().max(0.0) as u32;
        for b in first..count {
            let top = self.board_top(b);
            if top > area.bottom() {
                break;
            }
            boards.push(BoardInView { board: b, top });
            self.pieces(&vcx.read(), b, &mut hits);
        }
        self.boards = boards;
        self.map.put_hits(hits);
    }

    /// The pieces of board `b` (its plate, volumes and end piece), added to `out` in their order.
    pub(crate) fn pieces(&self, vcx: &ViewRead<'_>, b: u32, out: &mut Vec<Hit>) {
        let board = self.board(b);
        let top = self.board_top(b);
        let base = top + ts::SHELF_H - ts::BOARD;
        let tallest = ts::SHELF_H - ts::BOARD - ts::HEADROOM;
        let left = self.map.area().left() + ts::MARGIN;
        let shelf = board.shelf();
        if board.starts_shelf() {
            let plate_top = base - tallest / 2.0 - ts::PLATE_H / 2.0;
            let rect = Rect::from_min_size(v2(left, plate_top), v2(ts::PLATE_W - ts::PLATE_PAD, ts::PLATE_H));
            out.push(Hit { rect, spot: Spot::Plate(shelf) });
        }
        let start = left + ts::PLATE_W;
        let mut x = start;
        let mut place = |out: &mut Vec<Hit>, k: u32, volume: Volume, width: f32, shade: f32| {
            let h = tallest * ts::height(volume, shade);
            let rect = Rect::from_min_size(v2(x, base - h), v2(width, h));
            out.push(Hit { rect, spot: Spot::Book(shelf, k) });
            x += width + ts::GAP;
        };
        let sub = match board {
            Board::Sub(sub) => sub,
            Board::Own { row } => {
                let Some(sh) = self.shelved(vcx) else { return };
                let from = self.rows[row as usize] as usize;
                let to = self.rows.get(row as usize + 1).map_or(sh.files.len(), |&t| t as usize);
                for k in from..to.min(sh.files.len()) {
                    let item = sh.files[k];
                    let v = sh.volumes[k];
                    place(
                        out,
                        k as u32,
                        v,
                        ts::width(v, vcx.core.listing().item(item).size),
                        shade_of(vcx.core.listing().name(item)),
                    );
                }
                return;
            }
        };
        let Some(read) = self.shelf(vcx, sub) else { return };
        let listing = &read.shelf().listing;
        let width = |i: ItemIx| ts::width(read.shelf().volumes[i], listing.item(i).size);
        let n = self.placed(vcx, shelf);
        for (k, &i) in read.shown()[..n].iter().enumerate() {
            let shade = shade_of(listing.name(i));
            place(out, k as u32, read.shelf().volumes[i], width(i), shade);
        }
        if n < read.shown().len() {
            let h = tallest * ts::height(Volume::Paperback, 1.0);
            let rect = Rect::from_min_size(v2(x, base - h), v2(ts::MORE_W, h));
            out.push(Hit { rect, spot: Spot::More(sub) });
        }
    }

    /// How many volumes of `shelf` stand on its boards: all of the first shelf's, as many of a read subfolder's
    /// as fit one board beside its plate and end piece, none of an unread one's.
    pub(crate) fn placed(&self, vcx: &ViewRead<'_>, shelf: Shelf) -> usize {
        let Shelf::Sub(sub) = shelf else { return self.shelved(vcx).map_or(0, |sh| sh.files.len()) };
        let Some(read) = self.shelf(vcx, sub) else { return 0 };
        let room = self.map.area().right() - ts::MARGIN - (self.map.area().left() + ts::MARGIN + ts::PLATE_W);
        let listing = &read.shelf().listing;
        let width = |i: ItemIx| ts::width(read.shelf().volumes[i], listing.item(i).size);
        fill(read.shown().iter().map(|&i| width(i)), room, ts::GAP, ts::MORE_W)
    }

    /// The piece at the window point `p` in the last frame.
    pub(crate) fn spot(&self, p: filemar_ui_base::geom::V2) -> Option<Spot> {
        if !self.map.contains(p) {
            return None;
        }
        self.map.hits().iter().rev().find(|h| h.rect.contains(p)).map(|h| h.spot)
    }

    /// The rectangle of `spot` in the last frame.
    pub(crate) fn rect(&self, spot: Spot) -> Option<Rect> {
        self.map.hits().iter().find(|h| h.spot == spot).map(|h| h.rect)
    }

    /// The board under the window point `p` in the last frame.
    pub(crate) fn board_at(&self, p: filemar_ui_base::geom::V2) -> Option<u32> {
        let inside = self.map.contains(p);
        self.boards.iter().find(|b| inside && p.y >= b.top && p.y < b.top + ts::SHELF_H).map(|b| b.board)
    }
}

/// A number from 0 to 1 that a name always gets (a book's shade and height vary with it).
pub(crate) fn shade_of(name: &str) -> f32 {
    let h = name.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    (h >> 8) as f32 / (1u32 << 24) as f32
}

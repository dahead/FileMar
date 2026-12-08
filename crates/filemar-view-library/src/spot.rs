//! The pieces of the bookcase by what they are: a [`Spot`] names a volume, a plate or an end piece, a [`Hit`] is one
//! drawn in the last frame, a [`Shown`] a spot remembered with the path it showed (the shelves may change before it
//! is used again), a [`TipAt`] the piece a tooltip points at, a [`SpotId`] the number that tells tooltips apart.

use crate::model::{Shelf, SubShelf};
use filemar_ui_base::geom::Rect;
use std::path::PathBuf;

/// What lies under the pointer, or what the keyboard is on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Spot {
    /// A volume: its shelf and its place among the shelf's shown volumes.
    Book(Shelf, u32),
    /// The name plate of a shelf.
    Plate(Shelf),
    /// The end piece of a subfolder's shelf that holds more than one shelf width.
    More(SubShelf),
}

impl Spot {
    /// The plate of the shown folder's own shelf: it stands for nothing to select or open.
    pub(crate) const OWN_PLATE: Spot = Spot::Plate(Shelf::Own);

    pub(crate) fn shelf(self) -> Shelf {
        match self {
            Spot::Book(s, _) | Spot::Plate(s) => s,
            Spot::More(s) => Shelf::Sub(s),
        }
    }

    /// Whether the piece can be selected: a volume or a subfolder's plate.
    pub(crate) fn selectable(self) -> bool {
        match self {
            Spot::Book(..) | Spot::Plate(Shelf::Sub(_)) => true,
            Spot::Plate(Shelf::Own) | Spot::More(_) => false,
        }
    }

    /// The number that tells this spot's tooltip from every other spot's.
    pub(crate) fn id(self) -> SpotId {
        let shelf = |s: Shelf| s.sub().map_or(0, |sub| sub.index() as u64 + 1);
        SpotId(match self {
            Spot::Book(s, k) => (shelf(s) << 32) | u64::from(k),
            Spot::Plate(s) => (1 << 62) | shelf(s),
            Spot::More(s) => (1 << 63) | shelf(Shelf::Sub(s)),
        })
    }
}

/// A spot as one number, different for every spot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct SpotId(u64);

impl SpotId {
    /// The id of the tooltip of this spot, as the list tells tooltips apart.
    pub(crate) fn of_tip(self) -> (&'static str, usize) {
        ("library_tip", self.0 as usize)
    }
}

/// A piece drawn in the last frame: where it is and what it is.
#[derive(Clone, Copy)]
pub(crate) struct Hit {
    pub(crate) rect: Rect,
    pub(crate) spot: Spot,
}

/// A spot and the path it showed when it was remembered: it counts only while it still shows that path.
#[derive(Clone)]
pub(crate) struct Shown {
    pub(crate) spot: Spot,
    pub(crate) path: PathBuf,
}

/// The piece a tooltip points at: where it is on screen and what it is.
#[derive(Clone, Copy)]
pub(crate) struct TipAt {
    pub(crate) rect: Rect,
    pub(crate) spot: Spot,
}

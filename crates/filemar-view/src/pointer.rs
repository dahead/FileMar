//! Where the pointer is over the list's rows and what it holds: hover, the pressed row, an armed drag of the
//! selection, the rubber band, the grips of the painted rows, the tooltip of a shortened name, the action of a
//! group's head under it. The list's mouse handling (the app) changes it.

use super::core::{ItemRef, NamedRef};
use super::rows::{Band, GroupHit};
use filemar_core::zoom::ZoomStep;
use filemar_fs::listing::{ItemIx, Row};
use filemar_ui_base::geom::{Rect, V2};
use std::time::Instant;

/// Pointer movement after pressing on an item before it becomes a drag of the selection.
pub const DRAG_THRESHOLD: f32 = 6.0;

#[derive(Default)]
pub struct PointerState {
    /// Pointer position in window coordinates (last event).
    pub pos: V2,
    /// Row under the pointer.
    pub hovered: Option<Row>,
    /// The action of a group's head under the pointer.
    pub group: Option<GroupHit>,
    /// Row the primary button went down on (pressed look until release).
    pub pressed: Option<Row>,
    /// The primary button went down on an item and is still down: a GPUI drag now drags the selection.
    pub drag_armed: bool,
    /// Where the primary button went down on an item (drag threshold).
    pub press_pos: Option<V2>,
    /// Press on an already selected item without modifiers: on release without dragging, only this item stays
    /// selected (a drag moves the whole selection). Kept with its stamp and name: a reload of the folder finds it
    /// again by name, other items shown in between (a search, another folder) let it go.
    pub pending_single: Option<NamedRef>,
    pub band: Option<Band>,
    /// The items the band covers (a buffer kept between its moves).
    pub rows: Vec<ItemIx>,
    /// Time of the last autoscroll step of the band.
    pub band_tick: Option<Instant>,
    pub grips: Grips,
    /// The hovered item's name is shortened: its rectangle (window coordinates) and the item, for the tooltip
    /// (read in render, before the next paint sets it again: resolved, so other items shown by then show none).
    pub tip: Option<(Rect, ItemRef)>,
    pub zoom_wheel: ZoomWheel,
}

/// The part of a row that holds its item, in a view whose rows are wider than what they show of the item (details:
/// icon and name): a press there takes the item, to drag it, a press on the rest of the row draws the rubber band.
#[derive(Clone, Copy)]
struct Grip {
    item: ItemIx,
    /// Its left and right edge in window coordinates.
    left: f32,
    right: f32,
}

/// The grips of the rows of the last paint. A row painted without one holds its item everywhere.
#[derive(Default)]
pub struct Grips {
    painted: Vec<Grip>,
}

impl Grips {
    /// A new paint begins: its rows give their grips again.
    pub fn clear(&mut self) {
        self.painted.clear();
    }

    /// The row of `item` holds it from `left` to `right` (window coordinates).
    pub fn paint(&mut self, item: ItemIx, left: f32, right: f32) {
        self.painted.push(Grip { item, left, right });
    }

    /// Whether a press at window x `x` on the row of `item` takes the item (otherwise it draws the rubber band).
    pub fn holds(&self, item: ItemIx, x: f32) -> bool {
        self.painted.iter().find(|g| g.item == item).is_none_or(|g| (g.left..=g.right).contains(&x))
    }
}

/// The wheel's turning with Ctrl held, collected until it makes whole notches of one zoom step each: a touchpad sends
/// many small turns, a wheel turned fast several notches at once.
#[derive(Clone, Copy, Debug, Default)]
pub struct ZoomWheel {
    /// The notches turned and not yet spent on a step (up is positive).
    rest: f32,
}

impl ZoomWheel {
    /// Takes a turn of `notches` (up is positive) and gives the zoom steps it completes. Turning back drops what was
    /// collected the other way.
    pub fn turned(&mut self, notches: f32) -> impl Iterator<Item = ZoomStep> + use<> {
        if self.rest * notches < 0.0 {
            self.rest = 0.0;
        }
        self.rest += notches;
        let whole = self.rest.trunc();
        self.rest -= whole;
        let step = if whole > 0.0 { ZoomStep::In } else { ZoomStep::Out };
        std::iter::repeat_n(step, whole.abs() as usize)
    }

    /// The wheel turned for something else: what was collected is dropped.
    pub fn clear(&mut self) {
        self.rest = 0.0;
    }
}

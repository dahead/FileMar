//! Where the pointer is over the list's rows and what it holds: hover, the pressed row, an armed drag of the
//! selection, the rubber band, the tooltip of a shortened name, the action of a group's head under it. The list's mouse handling (the app) changes it.

use super::core::{ItemRef, NamedRef};
use super::rows::{Band, GroupHit};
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
    /// The hovered item's name is shortened: its rectangle (window coordinates) and the item, for the tooltip
    /// (read in render, before the next paint sets it again: resolved, so other items shown by then show none).
    pub tip: Option<(Rect, ItemRef)>,
    /// Ctrl+wheel movement not yet turned into a zoom step (touchpads send small deltas).
    pub zoom_rest: f32,
}

//! The timeline view of the list (`ViewMode::Timeline`, towers in core `timeline::skyline`): the shown items as a
//! skyline along one time axis (horizontal, oldest left, or vertical, oldest at the top, from the settings), one tower
//! per unit of time that holds items, its segments one item each in its class's tint and as tall as the logarithm of
//! its size (a folder: of its entry count), the axis labels on the ground below. Empty units take no room. The view
//! scales itself: a folder comes in with the unit that tells its items apart best while the whole skyline still fits
//! the view, its towers spread over the width; the wheel changes the pitch and goes on to the next finer or coarser
//! unit at its ends (kept until the tab opens another folder, saved with a folder's view), keeping the skyline's
//! length. Near the largest pitch the segments show their icon, name or thumbnail ([`detail`]); the hovered tower or
//! axis label is summed up on a plaque on the ground ([`plaque`]); the watcher's changes grow, crumble and fly
//! ([`live`]); Alt+hover and type-ahead light up their matches ([`spot`]). The scenery stands still ([`scenery`]):
//! the sky goes from deep night on the oldest side to dawn on the newest, the coarser unit stands as faint
//! silhouettes behind the towers, weekend days and night hours darken the ground, and files changed within the last
//! day have a lit window. The dots of a jump and the fade of a cut tower have tooltips ([`tips`]); a far way to the
//! keyboard's item or a label's range glides ([`glide`]). Items are the list's own, so selection, commands, context
//! menu and drags work as in every view ([`input`] for mouse and keys, [`paint`], [`axis`] and [`fx`] for a frame,
//! [`frame`] for where things lie on screen, [`zoom`] for the pitch, [`sync`] for the towers, [`scan`] for the
//! folders' entry counts).

mod axis;
mod detail;
mod frame;
mod fx;
mod glide;
mod input;
mod list_view;
mod live;
mod paint;
mod plaque;
mod scan;
mod scenery;
mod spot;
mod sync;
mod tips;
mod zoom;

use frame::{Frame, Hit, Stand};
use zoom::Zoom;

use super::built::{Built, ViewStamp};
use super::core::ListCore;
use super::core::NamedRef;
use super::geom::{Rect, V2, v2};
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::theme::timeline as tm;
use filemar_core::settings::ViewMode;
use filemar_fs::listing::SortKey;
use filemar_fs::listing::{ItemIx, ItemVec};
use filemar_scenes::scape::Tree;
use filemar_scenes::timeline::Skyline;
use filemar_scenes::timeline::{Shape, TimeUnit};
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

/// What the items' times and classes come from: the shown items, what they hold (content version) and the date
/// shown.
type ItemsKey = (ViewStamp, u64, SortKey);

/// The items in the skyline's order, and each item's position in it (`u32::MAX`: not shown).
#[derive(Default)]
pub(super) struct Order {
    pub(crate) by_pos: Vec<ItemIx>,
    item_pos: ItemVec<u32>,
}

impl Order {
    /// The position of `item` in the skyline's order.
    pub(super) fn pos_of(&self, item: ItemIx) -> Option<usize> {
        self.item_pos.get(item).filter(|&&p| p != u32::MAX).map(|&p| p as usize)
    }
}

pub(super) struct Timeline {
    /// Scratch buffer for the axis labels.
    buf: String,
    sky: Skyline,
    /// The items in the skyline's order, for the towers (counted by `placed`) and the shown items they were built
    /// for.
    order: Built<(u64, ViewStamp), Order>,
    items_built: Option<ItemsKey>,
    /// The unit the towers were built for.
    built_unit: Option<TimeUnit>,
    /// Counts the folder scans that arrived; the weights are set for one of them.
    scans: u64,
    weighed: Option<u64>,
    /// Counts the builds of the towers (a press on a segment is void once they were built anew).
    placed: u64,
    /// Scratch: the time and the class rank of each row, and the items' time span.
    times: Vec<i64>,
    classes: Vec<u8>,
    span: (i64, i64),
    /// Scratch: the items' times ascending.
    sorted: Vec<i64>,
    unit: TimeUnit,
    fitting: Vec<TimeUnit>,
    /// What each fitting unit makes of the items, coarsest first.
    shapes: Vec<(TimeUnit, Shape)>,
    /// The unit that fits the items best.
    automatic: TimeUnit,
    /// The folder and the unit the view was set up for.
    scaled_for: Option<(PathBuf, TimeUnit)>,
    /// A new unit lands with this time at this screen position along the axis.
    pending_anchor: Option<(i64, f32)>,
    pitch: f32,
    /// The pitch spreads the towers over the view (until the user zooms).
    fitted: bool,
    /// The pitch a new unit reached by zooming starts with (the skyline keeps its length).
    pending_pitch: Option<f32>,
    /// The unit changes because the user asked for it (by zooming), not because another fits the items better.
    unit_requested: bool,
    zoom: Option<Zoom>,
    glide: Option<glide::Glide>,
    frame: Frame,
    hovered: Option<Hit>,
    /// Axis labels of the last paint.
    labels: Vec<(Rect, i64, i64)>,
    /// The summary of the hovered tower or label.
    plaque: plaque::PlaqueCache,
    /// The watcher's changes on screen.
    live: live::Live,
    /// The items lit by Alt+hover or type-ahead.
    spot: spot::Spot,
    input: input::InputState,
    fx: fx::Effects,
    /// The lit windows.
    recent: scenery::Recent,
    /// The cursor item the view last scrolled to.
    followed: Option<NamedRef>,
    scan: scan::ScanState,
    /// The folders' entry counts and each folder's node in them, by name (a reload numbers the items anew).
    folders: Option<Arc<Tree>>,
    folder_nodes: HashMap<OsString, u32>,
}

impl Default for Timeline {
    fn default() -> Self {
        Timeline {
            buf: String::new(),
            sky: Skyline::default(),
            order: Built::default(),
            items_built: None,
            built_unit: None,
            scans: 0,
            weighed: None,
            placed: 0,
            times: Vec::new(),
            classes: Vec::new(),
            span: (0, 0),
            sorted: Vec::new(),
            unit: TimeUnit::Months,
            fitting: Vec::new(),
            shapes: Vec::new(),
            automatic: TimeUnit::Months,
            scaled_for: None,
            pending_anchor: None,
            pitch: tm::PITCH,
            fitted: true,
            pending_pitch: None,
            unit_requested: false,
            zoom: None,
            glide: None,
            frame: Frame::default(),
            hovered: None,
            labels: Vec::new(),
            plaque: Default::default(),
            live: Default::default(),
            spot: Default::default(),
            input: Default::default(),
            fx: Default::default(),
            recent: Default::default(),
            followed: None,
            scan: Default::default(),
            folders: None,
            folder_nodes: HashMap::new(),
        }
    }
}

impl Timeline {
    /// The scroll offset along the axis, and setting it.
    fn offset(&self, vcx: &ViewRead<'_>) -> f32 {
        if self.frame.vertical { vcx.core.viewport().scroll().offset.y } else { vcx.core.viewport().scroll().offset.x }
    }

    fn set_offset(&mut self, vcx: &mut ViewMut<'_>, offset: f32) {
        if self.frame.vertical {
            vcx.core.viewport_mut().scroll_mut().offset.y = offset;
        } else {
            vcx.core.viewport_mut().scroll_mut().offset.x = offset;
        }
    }

    /// The items in the skyline's order, while the towers were built for the items shown now; `None` between a
    /// change of the list and the next paint.
    pub(super) fn order(&self, vcx: &ViewRead<'_>) -> Option<&Order> {
        self.order.get((self.placed, vcx.core.view_stamp()))
    }

    /// Whether the towers were built for the items shown now (input before the next paint may find them stale).
    fn current(&self, vcx: &ViewRead<'_>) -> bool {
        self.order(vcx).is_some()
    }

    /// The row of the item under window point `p` (drop targets).
    pub(super) fn row_under(&self, vcx: &ViewRead<'_>, p: V2) -> Option<usize> {
        if !self.current(vcx) {
            return None;
        }
        let pos = self.hit(p)?.segment()?;
        self.sky.order().get(pos).map(|&row| row as usize)
    }

    /// The view counts the cursor item as followed (it scrolls there, or the user put it there).
    fn follows_cursor(&mut self, core: &ListCore) {
        self.followed = core.sel().cursor().map(|c| core.content().named_ref(c));
    }

    /// The position of `item` in the skyline's order, while it is the one of the items shown now.
    fn pos_of(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<usize> {
        self.order(vcx)?.pos_of(item)
    }

    /// Where the rename field goes in the timeline: beside the item's segment.
    pub(super) fn rename_rect(&self, vcx: &ViewRead<'_>, item: ItemIx, height: f32) -> Option<Rect> {
        let seg = self.segment_rect(self.pos_of(vcx, item)?)?;
        let area = self.frame.area;
        let x = (seg.right() + 8.0).min(area.right() - tm::RENAME_WIDTH - 4.0).max(area.left() + 4.0);
        let y = (seg.center().y - height / 2.0).clamp(area.top() + 4.0, area.bottom() - height - 4.0);
        Some(Rect::from_min_size(v2(x, y), v2(tm::RENAME_WIDTH, height)))
    }

    /// The date the timeline shows: the sorted date column's, else the modified date.
    fn source(&self, vcx: &ViewRead<'_>) -> SortKey {
        match vcx.core.shown().sort().key {
            k @ (SortKey::Created | SortKey::Accessed | SortKey::Changed) => k,
            _ => SortKey::Modified,
        }
    }

    /// The unit the timeline's towers stand in, once there are towers.
    pub(in crate::list) fn unit(&self, vcx: &ViewRead<'_>) -> Option<TimeUnit> {
        self.built_unit.filter(|_| vcx.core.mode() == ViewMode::Timeline && !self.sky.is_empty())
    }

    /// What the status bar says of the timeline: the date it shows and the unit of its towers ("Timeline: Date
    /// created · months"), since the view itself shows neither.
    pub(in crate::list) fn status(&self, vcx: &ViewRead<'_>) -> Option<String> {
        use super::columns::label;
        use filemar_core::settings::Column;
        let date = label(match self.source(vcx) {
            SortKey::Created => Column::Created,
            SortKey::Accessed => Column::Accessed,
            SortKey::Changed => Column::Changed,
            _ => Column::Modified,
        });
        Some(match self.unit(vcx)? {
            TimeUnit::Years => filemar_i18n::tf!("timeline.status_years", date),
            TimeUnit::Months => filemar_i18n::tf!("timeline.status_months", date),
            TimeUnit::Days => filemar_i18n::tf!("timeline.status_days", date),
            TimeUnit::Hours => filemar_i18n::tf!("timeline.status_hours", date),
        })
    }

    /// The view was switched to the timeline: it comes in with its time travel.
    pub(super) fn entered(&mut self) {
        self.scaled_for = None;
    }
}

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
//! [`sync`] for the towers, [`scan`] for the folders' entry counts).

mod axis;
mod detail;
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

use super::FileList;
use super::built::{Built, ViewStamp};
use super::content::ItemRef;
use super::core::ListCore;
use super::geom::{Rect, V2, v2};
use crate::list::view_cx::{ListRequest, ViewMut, ViewRead};
use crate::theme::timeline as tm;
use filemar_core::listing::sort::SortKey;
use filemar_core::listing::{ItemIx, ItemVec};
use filemar_core::scape::scan::Tree;
use filemar_core::settings::ViewMode;
use filemar_core::timeline::skyline::Skyline;
use filemar_core::timeline::{self, Shape, TimeUnit};
use gpui::Context;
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
    pub by_pos: Vec<ItemIx>,
    item_pos: ItemVec<u32>,
}

impl Order {
    /// The position of `item` in the skyline's order.
    pub fn pos_of(&self, item: ItemIx) -> Option<usize> {
        self.item_pos.get(item).filter(|&&p| p != u32::MAX).map(|&p| p as usize)
    }
}

/// What lies under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    /// A segment: its position in the skyline's order.
    Segment(usize),
    /// A label of the axis: the time range it names.
    Label(i64, i64),
    /// The dots of the jump over empty units before tower `.0`.
    Gap(usize),
    /// The fade of a cut tower (or the mark above it), and its highest segment still seen (what a press takes).
    Cut { tower: usize, pos: usize },
}

impl Hit {
    /// The segment a press on it takes.
    fn segment(self) -> Option<usize> {
        match self {
            Hit::Segment(pos) | Hit::Cut { pos, .. } => Some(pos),
            Hit::Label(..) | Hit::Gap(_) => None,
        }
    }
}

/// Where the skyline lies in the view: `u` runs along the axis (lane positions, 0 at the first tower), `v` away
/// from it (positive: up into the sky, or right in the vertical view; negative: the ground with the labels).
#[derive(Clone, Copy, Default)]
struct Frame {
    area: Rect,
    vertical: bool,
    /// Screen coordinate across the axis where the axis lies.
    axis: f32,
    /// Screen coordinate along the axis of lane position 0.
    zero: f32,
    /// Room for the towers (pixels away from the axis).
    sky: f32,
    /// Pixels per unit of height.
    unit: f32,
}

impl Frame {
    fn point(&self, u: f32, v: f32) -> V2 {
        if self.vertical { v2(self.axis + v, self.zero + u) } else { v2(self.zero + u, self.axis - v) }
    }

    fn rect(&self, u0: f32, u1: f32, v0: f32, v1: f32) -> Rect {
        Rect::from_two_pos(self.point(u0, v0), self.point(u1, v1))
    }

    fn uv(&self, p: V2) -> (f32, f32) {
        if self.vertical { (p.y - self.zero, p.x - self.axis) } else { (p.x - self.zero, self.axis - p.y) }
    }

    /// Screen coordinate along the axis of a point, and the view's extent along it.
    fn along(&self, p: V2) -> f32 {
        if self.vertical { p.y } else { p.x }
    }

    fn start(&self) -> f32 {
        if self.vertical { self.area.top() } else { self.area.left() }
    }

    fn end(&self) -> f32 {
        if self.vertical { self.area.bottom() } else { self.area.right() }
    }

    fn length(&self) -> f32 {
        self.end() - self.start()
    }

    /// The lane positions in view.
    fn lane_range(&self) -> (f32, f32) {
        (self.start() - self.zero, self.end() - self.zero)
    }
}

/// How a tower stands on screen: its height, whether it is cut at the reference height, and pixels per unit of its
/// segments.
#[derive(Clone, Copy)]
struct Stand {
    h: f32,
    cut: bool,
    scale: f32,
}

impl Stand {
    /// How far the fade of a cut tower reaches down from its top.
    fn fade(&self) -> f32 {
        tm::CUT_FADE.min(self.h / 2.0)
    }

    /// A segment starting this high is hidden by the fade of a cut tower (none in a tower that is not cut).
    fn hidden_from(&self) -> f32 {
        if self.cut { self.h - self.fade() / 2.0 } else { f32::INFINITY }
    }

    /// The mark above a cut tower that stands for its hidden segments (selected ones, the keyboard's item).
    fn mark(&self) -> (f32, f32) {
        let v0 = self.h + tm::HIDDEN_GAP;
        (v0, v0 + tm::HIDDEN_MARK)
    }
}

/// A change of the pitch (zoom): from and to, keeping lane coordinate `anchor` (in pitches) at screen position
/// `at` along the axis.
#[derive(Clone, Copy)]
struct Zoom {
    from: f32,
    to: f32,
    start: f64,
    duration: f32,
    anchor: f32,
    at: f32,
}

impl Zoom {
    /// The pitch at time `now`, and whether the move is over.
    fn at(&self, now: f64) -> (f32, bool) {
        let t = if self.duration <= 0.0 { 1.0 } else { (((now - self.start) as f32) / self.duration).clamp(0.0, 1.0) };
        let k = 1.0 - (1.0 - t).powi(3);
        (self.from * (self.to / self.from).powf(k), t >= 1.0)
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
    followed: Option<ItemRef>,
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

/// Pitches a skyline of `shape` takes along the axis: one per tower, a little more per jump.
fn slots(shape: &Shape) -> f32 {
    (shape.towers as f32 + shape.jumps as f32 * tm::JUMP_SHARE).max(1.0)
}

impl Timeline {
    fn slots(&self, unit: TimeUnit) -> Option<f32> {
        self.shapes.iter().find(|s| s.0 == unit).map(|s| slots(&s.1))
    }

    /// Room for the towers along the axis.
    fn room(&self) -> f32 {
        (self.frame.length() - 2.0 * tm::LANE_PAD).max(1.0)
    }

    /// Room before the first tower: the padding, and half the room left where the skyline is shorter than the view
    /// (it stands in the middle).
    fn lead(&self) -> f32 {
        tm::LANE_PAD + ((self.room() - self.sky.length()) / 2.0).max(0.0)
    }

    /// The pitch that spreads the towers of `unit` over the view.
    fn fit_pitch(&self, unit: TimeUnit) -> f32 {
        self.slots(unit).map_or(tm::PITCH, |n| (self.room() / n).clamp(tm::PITCH_MIN, tm::PITCH_MAX))
    }

    /// The unit that tells the items apart best in stacks while its whole skyline fits the view at a readable
    /// pitch.
    fn pick_automatic(&self) -> TimeUnit {
        let room = self.room();
        timeline::automatic(&self.shapes, self.sorted.len(), |s| room / slots(s) >= tm::PITCH_COMFORT)
    }

    /// A tower's width.
    fn bar(&self) -> f32 {
        (self.sky.pitch() * tm::BAR_SHARE).max(tm::BAR_MIN)
    }

    /// How tower `i` stands on screen, grown by `grow`.
    fn stand(&self, i: usize, grow: f32) -> Stand {
        let units = self.sky.towers[i].units;
        let cut = units > self.sky.reference;
        let h = (units.min(self.sky.reference) * self.frame.unit).max(tm::TOWER_MIN).min(self.frame.sky) * grow;
        // A tower raised to the least height spreads its segments over it.
        let scale = if units * self.frame.unit < tm::TOWER_MIN { h / units.max(1e-3) } else { self.frame.unit * grow };
        Stand { h, cut, scale }
    }

    /// Where the segment at position `pos` of a tower standing as `st` lies across the axis (at least a pixel); one
    /// the fade of a cut tower hides is the tower's mark above it.
    fn span(&self, pos: usize, st: Stand) -> (f32, f32) {
        let v0 = self.sky.base[pos] * st.scale;
        if v0 >= st.hidden_from() {
            return st.mark();
        }
        let v1 = ((self.sky.base[pos] + self.sky.weight[pos]) * st.scale).min(st.h);
        (v0, v1.max(v0 + 1.0))
    }

    /// The first position of tower `i` the fade hides (the end of the tower's positions where it hides none).
    fn first_hidden(&self, i: usize, st: Stand) -> usize {
        let r = self.sky.towers[i].positions();
        r.start + self.sky.base[r.clone()].partition_point(|&b| b * st.scale < st.hidden_from())
    }

    /// The segment at position `pos` on screen (at full height); a hidden one is its tower's mark.
    fn segment_rect(&self, pos: usize) -> Option<Rect> {
        let i = self.sky.tower_of(pos)?;
        let (v0, v1) = self.span(pos, self.stand(i, 1.0));
        let u = self.sky.towers[i].u;
        Some(self.frame.rect(u, u + self.bar(), v0, v1))
    }

    /// The time of the tower at screen position `along`, else of the nearest one.
    fn time_at(&self, along: f32) -> Option<i64> {
        let u = along - self.frame.zero;
        let i = self.sky.tower_at(u).or_else(|| {
            let i = self.sky.towers.partition_point(|t| t.u <= u);
            Some(i.min(self.sky.towers.len().checked_sub(1)?))
        })?;
        Some(self.sky.towers[i].start)
    }
}

impl Timeline {
    /// The scroll offset along the axis, and setting it.
    fn offset(&self, vcx: &ViewRead<'_>) -> f32 {
        if self.frame.vertical { vcx.core.scroll.offset.y } else { vcx.core.scroll.offset.x }
    }

    fn set_offset(&mut self, vcx: &mut ViewMut<'_>, offset: f32) {
        if self.frame.vertical {
            vcx.core.scroll.offset.y = offset;
        } else {
            vcx.core.scroll.offset.x = offset;
        }
    }

    /// What lies under window point `p` in the last paint.
    fn hit(&self, p: V2) -> Option<Hit> {
        if !self.frame.area.contains(p) {
            return None;
        }
        if let Some(&(_, from, to)) = self.labels.iter().find(|(r, ..)| r.contains(p)) {
            return Some(Hit::Label(from, to));
        }
        let (u, v) = self.frame.uv(p);
        // The bar with a little room around a thin one.
        let slack = ((tm::BAR_MIN * 3.0 - self.bar()) / 2.0).max(0.0);
        let next = self.sky.towers.partition_point(|t| t.u <= u);
        if v.abs() <= tm::GAP_HOT
            && next > 0
            && self.sky.towers.get(next).is_some_and(|t| t.after_jump)
            && u > self.sky.towers[next - 1].u + self.bar() + slack
        {
            return Some(Hit::Gap(next));
        }
        let i = self.sky.tower_at(u)?;
        let du = u - self.sky.towers[i].u;
        let st = self.stand(i, 1.0);
        let top = if st.cut { st.mark().1 } else { st.h } + 1.0;
        if du > self.bar() + slack || v < 0.0 || v > top {
            return None;
        }
        let cut = st.cut && v >= st.h - st.fade();
        // In the fade of a cut tower: its highest segment still seen, not one the fade hides.
        let v = v.min(st.hidden_from() - 0.5);
        let units = (v / st.scale).min(self.sky.towers[i].units);
        let pos = self.sky.segment_at(i, units)?;
        Some(if cut { Hit::Cut { tower: i, pos } } else { Hit::Segment(pos) })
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
        self.sky.order.get(pos).map(|&row| row as usize)
    }

    /// The view counts the cursor item as followed (it scrolls there, or the user put it there).
    fn follows_cursor(&mut self, core: &ListCore) {
        self.followed = core.sel.cursor.map(|c| core.item_ref(c));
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

    /// The wheel and the zoom commands: the pitch grows (`factor` > 1) or shrinks around screen position `at`
    /// along the axis; past its ends the next finer or coarser unit takes over.
    fn zoom_at(&mut self, vcx: &mut ViewMut<'_>, factor: f32, at: f32, cx: &mut Context<FileList>) {
        let target = self.zoom.map_or(self.pitch, |z| z.to) * factor;
        let next = if target > tm::PITCH_MAX {
            self.unit.finer()
        } else if target < tm::PITCH_MIN {
            self.unit.coarser()
        } else {
            None
        };
        if let Some(unit) = next.filter(|u| self.fitting.contains(u)) {
            // The new unit starts with the skyline as long as the zoom would have made it.
            let pitch = match (self.slots(self.unit), self.slots(unit)) {
                (Some(old), Some(new)) => target * old / new,
                _ => tm::PITCH,
            };
            self.pending_anchor = self.time_at(at).map(|t| (t, at));
            self.pending_pitch = Some(pitch.clamp(tm::PITCH_MIN, tm::PITCH_MAX));
            return self.set_unit_at(vcx, unit, cx);
        }
        self.fitted = false;
        self.stop_glide();
        let to = target.clamp(tm::PITCH_MIN, tm::PITCH_MAX);
        let pitch = self.sky.pitch().max(1.0);
        let anchor = (at - self.frame.zero) / pitch;
        let duration = crate::anim::duration(tm::ZOOM_DURATION, &crate::shared::Shared::get(cx).settings);
        let from = self.zoom.map_or(self.pitch, |z| z.at(crate::anim::now()).0);
        self.zoom = Some(Zoom { from, to, start: crate::anim::now(), duration, anchor, at });
        cx.notify();
    }

    /// One zoom step around the middle of the view (Ctrl+Plus, Ctrl+Minus).
    pub(super) fn zoom_step(&mut self, vcx: &mut ViewMut<'_>, larger: bool, cx: &mut Context<FileList>) {
        let factor = if larger { tm::ZOOM_STEP } else { 1.0 / tm::ZOOM_STEP };
        let f = self.frame;
        self.zoom_at(vcx, factor, (f.start() + f.end()) / 2.0, cx);
    }

    fn set_unit_at(&mut self, vcx: &mut ViewMut<'_>, unit: TimeUnit, cx: &mut Context<FileList>) {
        self.unit_requested = unit != self.unit;
        vcx.request(ListRequest::SetTimelineUnit(unit));
        cx.notify();
    }

    /// The date the timeline shows: the sorted date column's, else the modified date.
    fn source(&self, vcx: &ViewRead<'_>) -> SortKey {
        match vcx.core.sort.key {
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
            TimeUnit::Years => filemar_core::tf!("timeline.status_years", date),
            TimeUnit::Months => filemar_core::tf!("timeline.status_months", date),
            TimeUnit::Days => filemar_core::tf!("timeline.status_days", date),
            TimeUnit::Hours => filemar_core::tf!("timeline.status_hours", date),
        })
    }

    /// The view was switched to the timeline: it comes in with its time travel.
    pub(super) fn entered(&mut self) {
        self.scaled_for = None;
    }
}

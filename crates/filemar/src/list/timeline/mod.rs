//! The timeline view of the list (`ViewMode::Timeline`, towers in core `timeline::skyline`): the shown items as a
//! skyline along one time axis (horizontal, oldest left, or vertical, oldest at the top, from the settings), one
//! tower per unit of time that holds items, its segments one item each in its class's tint and as tall as the
//! logarithm of its size (a folder: of its entry count), the axis labels on the ground below. Empty units take no
//! room. The view scales itself: a folder comes in with the unit that tells its items apart best while the whole
//! skyline still fits the view, its towers spread over the width; the wheel changes the pitch and goes on to the
//! next finer or coarser unit at its ends (remembered per folder), keeping the skyline's length. Items are the list's own, so selection, commands, context menu and drags work as in every view ([`input`] for
//! mouse and keys, [`paint`], [`axis`] and [`fx`] for a frame, [`sync`] for the towers, [`scan`] for the folders'
//! entry counts).

mod axis;
mod fx;
mod input;
mod paint;
mod scan;
mod sync;

use super::FileList;
use super::geom::{Rect, V2, v2};
use crate::theme::timeline as tm;
use filemar_core::listing::sort::SortKey;
use filemar_core::scape::scan::Tree;
use filemar_core::settings::ViewMode;
use filemar_core::timeline::skyline::Skyline;
use filemar_core::timeline::{self, Shape, TimeUnit};
use gpui::Context;
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

/// What the items' order and classes come from: view version, load generation, content version and the date shown.
type ItemsKey = (u64, u64, u64, SortKey);

/// What lies under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    /// A segment: its position in the skyline's order.
    Segment(usize),
    /// A label of the axis: the time range it names.
    Label(i64, i64),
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
    sky: Skyline,
    /// The items in the skyline's order.
    by_pos: Vec<u32>,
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
    /// The unit changes because the user asked for it (zoom, menu), not because another fits the items better.
    unit_requested: bool,
    zoom: Option<Zoom>,
    frame: Frame,
    hovered: Option<Hit>,
    /// Axis labels of the last paint.
    labels: Vec<(Rect, i64, i64)>,
    input: input::InputState,
    fx: fx::Effects,
    /// The cursor item the view last scrolled to.
    followed: Option<u32>,
    scan: scan::ScanState,
    /// The folders' entry counts and each folder's node in them, by name (a reload numbers the items anew).
    folders: Option<Arc<Tree>>,
    folder_nodes: HashMap<OsString, u32>,
}

impl Default for Timeline {
    fn default() -> Self {
        Timeline {
            sky: Skyline::default(),
            by_pos: Vec::new(),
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
            frame: Frame::default(),
            hovered: None,
            labels: Vec::new(),
            input: Default::default(),
            fx: Default::default(),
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

    /// Tower `i`'s height on screen (grown by `grow`), and whether it is cut at the reference height.
    fn tower_height(&self, i: usize, grow: f32) -> (f32, bool) {
        let units = self.sky.towers[i].units;
        let cut = units > self.sky.reference;
        let h = (units.min(self.sky.reference) * self.frame.unit).max(tm::TOWER_MIN).min(self.frame.sky);
        (h * grow, cut)
    }

    /// The segment at position `pos` on screen (at full height), if it is shown.
    fn segment_rect(&self, pos: usize) -> Option<Rect> {
        let i = self.sky.tower_of(pos)?;
        let (h, _) = self.tower_height(i, 1.0);
        let unit = self.frame.unit;
        let v0 = self.sky.base[pos] * unit;
        if v0 >= h {
            return None;
        }
        let v1 = ((self.sky.base[pos] + self.sky.weight[pos]) * unit).min(h).max(v0 + 1.0);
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

impl FileList {
    pub(super) fn is_timeline(&self) -> bool {
        self.mode == ViewMode::Timeline
    }

    /// The scroll offset along the axis, and setting it.
    fn timeline_offset(&self) -> f32 {
        if self.timeline.frame.vertical { self.scroll.offset.y } else { self.scroll.offset.x }
    }

    fn set_timeline_offset(&mut self, offset: f32) {
        if self.timeline.frame.vertical {
            self.scroll.offset.y = offset;
        } else {
            self.scroll.offset.x = offset;
        }
    }

    /// What lies under window point `p` in the last paint.
    fn timeline_hit(&self, p: V2) -> Option<Hit> {
        let tl = &self.timeline;
        if !tl.frame.area.contains(p) {
            return None;
        }
        if let Some(&(_, from, to)) = tl.labels.iter().find(|(r, ..)| r.contains(p)) {
            return Some(Hit::Label(from, to));
        }
        let (u, v) = tl.frame.uv(p);
        let i = tl.sky.tower_at(u)?;
        // The bar with a little room around a thin one.
        let slack = ((tm::BAR_MIN * 3.0 - tl.bar()) / 2.0).max(0.0);
        let du = u - tl.sky.towers[i].u;
        let (h, _) = tl.tower_height(i, 1.0);
        if du > tl.bar() + slack || v < 0.0 || v > h + 1.0 {
            return None;
        }
        let units = (v / tl.frame.unit).min(tl.sky.towers[i].units);
        tl.sky.segment_at(i, units).map(Hit::Segment)
    }

    /// Whether the towers were built for the items shown now (input before the next paint may find them stale).
    fn timeline_current(&self) -> bool {
        self.timeline.items_built.is_some_and(|k| k.0 == self.view_version && k.1 == self.load_generation)
    }

    /// The row of the item under window point `p` (drop targets).
    pub(super) fn timeline_row_at(&self, p: V2) -> Option<usize> {
        if !self.timeline_current() {
            return None;
        }
        match self.timeline_hit(p)? {
            Hit::Segment(pos) => self.timeline.sky.order.get(pos).map(|&row| row as usize),
            _ => None,
        }
    }

    /// The position of `item` in the skyline's order.
    fn timeline_pos_of(&self, item: u32) -> Option<usize> {
        let row = super::selection::row_of(&self.view, item)?;
        self.timeline.sky.position.get(row).map(|&p| p as usize)
    }

    /// Where the rename field goes in the timeline: beside the item's segment.
    pub(super) fn timeline_rename_rect(&self, item: u32, height: f32) -> Option<Rect> {
        let seg = self.timeline.segment_rect(self.timeline_pos_of(item)?)?;
        let area = self.timeline.frame.area;
        let x = (seg.right() + 8.0).min(area.right() - tm::RENAME_WIDTH - 4.0).max(area.left() + 4.0);
        let y = (seg.center().y - height / 2.0).clamp(area.top() + 4.0, area.bottom() - height - 4.0);
        Some(Rect::from_min_size(v2(x, y), v2(tm::RENAME_WIDTH, height)))
    }

    /// The tooltip of a segment: name, date and size (a folder: its count of entries, once counted).
    pub(super) fn timeline_tip_text(&self, item: u32) -> String {
        let i = item as usize;
        let mut text = self.display_name(i).to_owned();
        let mut buf = String::new();
        filemar_core::datetime::current().write(self.timeline_time(i), filemar_core::datetime::now(), &mut buf);
        if !buf.is_empty() {
            text.push_str("  ·  ");
            text.push_str(&buf);
        }
        buf.clear();
        if self.listing.item(i).is_dir() {
            if let Some(n) = self.timeline_folder_count(item) {
                super::format::thousands(u64::from(n), &mut buf);
                buf = filemar_core::tn!("common.items", n as usize, buf);
            }
        } else {
            super::format::size_human(self.listing.item(i).size, &mut buf);
        }
        if !buf.is_empty() {
            text.push_str("  ·  ");
            text.push_str(&buf);
        }
        text
    }

    /// The wheel and the zoom commands: the pitch grows (`factor` > 1) or shrinks around screen position `at`
    /// along the axis; past its ends the next finer or coarser unit takes over.
    fn timeline_zoom_at(&mut self, factor: f32, at: f32, cx: &mut Context<Self>) {
        let tl = &self.timeline;
        let target = tl.zoom.map_or(tl.pitch, |z| z.to) * factor;
        let next = if target > tm::PITCH_MAX {
            tl.unit.finer()
        } else if target < tm::PITCH_MIN {
            tl.unit.coarser()
        } else {
            None
        };
        if let Some(unit) = next.filter(|u| tl.fitting.contains(u)) {
            // The new unit starts with the skyline as long as the zoom would have made it.
            let pitch = match (tl.slots(tl.unit), tl.slots(unit)) {
                (Some(old), Some(new)) => target * old / new,
                _ => tm::PITCH,
            };
            self.timeline.pending_anchor = tl.time_at(at).map(|t| (t, at));
            self.timeline.pending_pitch = Some(pitch.clamp(tm::PITCH_MIN, tm::PITCH_MAX));
            return self.set_timeline_unit_at(unit, cx);
        }
        self.timeline.fitted = false;
        let tl = &self.timeline;
        let to = target.clamp(tm::PITCH_MIN, tm::PITCH_MAX);
        let pitch = tl.sky.pitch().max(1.0);
        let anchor = (at - tl.frame.zero) / pitch;
        let duration = crate::anim::duration(tm::ZOOM_DURATION, &crate::shared::Shared::get(cx).settings);
        let from = tl.zoom.map_or(tl.pitch, |z| z.at(crate::anim::now()).0);
        self.timeline.zoom = Some(Zoom { from, to, start: crate::anim::now(), duration, anchor, at });
        cx.notify();
    }

    /// One zoom step around the middle of the view (Ctrl+Plus, Ctrl+Minus).
    pub(super) fn timeline_zoom(&mut self, larger: bool, cx: &mut Context<Self>) {
        let factor = if larger { tm::ZOOM_STEP } else { 1.0 / tm::ZOOM_STEP };
        let f = self.timeline.frame;
        self.timeline_zoom_at(factor, (f.start() + f.end()) / 2.0, cx);
    }

    /// The units the timeline offers for the shown items (empty outside the timeline).
    pub fn timeline_units(&self) -> &[TimeUnit] {
        if self.is_timeline() { &self.timeline.fitting } else { &[] }
    }

    /// The unit the timeline shows (`None` outside the timeline).
    pub fn timeline_unit(&self) -> Option<TimeUnit> {
        self.is_timeline().then_some(self.timeline.unit)
    }

    /// Shows the timeline in `unit` (remembered for the folder), landing on the time in the middle of the view.
    pub fn set_timeline_unit(&mut self, unit: TimeUnit, cx: &mut Context<Self>) {
        let f = self.timeline.frame;
        let mid = (f.start() + f.end()) / 2.0;
        self.timeline.pending_anchor = self.timeline.time_at(mid).map(|t| (t, mid));
        self.set_timeline_unit_at(unit, cx);
    }

    fn set_timeline_unit_at(&mut self, unit: TimeUnit, cx: &mut Context<Self>) {
        self.timeline.unit_requested = unit != self.timeline.unit;
        self.look.timeline_unit = Some(unit);
        self.edit_look(cx, |l| l.timeline_unit = Some(unit));
        cx.notify();
    }

    /// The view was switched to the timeline: it comes in with its time travel.
    pub(super) fn timeline_entered(&mut self) {
        self.timeline.scaled_for = None;
    }
}

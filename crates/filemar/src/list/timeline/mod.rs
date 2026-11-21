//! The timeline view of the list (`ViewMode::Timeline`, layout in core `timeline`): the shown items on one
//! continuous time axis, left to right or (vertical) top to bottom with the newest on top. There are no modes and no
//! buttons on it: one zoom value drives the scale, every region shows the finest grouping that fits (files, or
//! clusters of a calendar unit), empty time shrinks to small gap markers that name their length. Zooming keeps the
//! point under the pointer in place; regroupings move cards from where they were ([`motion`]). Items are the
//! list's own, so selection, commands, context menu and drags work as in every view.
//!
//! [`sync`] brings data, scale and layout up to date before a frame, [`paint`], [`card`] and [`axis`] draw it,
//! [`input`] and [`keys`] handle mouse and keys, [`overview`] the overview strip, [`hover`] tooltips and previews,
//! [`goto`] the go to date field, the history of jumps and where a folder's timeline was left, [`scan`] the folders'
//! counts and mosaics.

mod axis;
mod card;
mod goto;
mod hover;
mod input;
mod keys;
mod motion;
mod overview;
mod paint;
mod scan;
mod sync;

use super::FileList;
use super::geom::{Rect, V2, v2};
use crate::theme::timeline as tm;
use filemar_core::settings::ViewMode;
use filemar_core::timeline::groups::Groups;
use filemar_core::timeline::layout::{BlockKind, Layout, Params};
use filemar_core::timeline::{DateField, Spot};
use gpui::Context;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// What the order and the groups are built from: view version, load generation, content version, date shown.
type BuildKey = (u64, u64, u64, DateField);

/// What lies under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    /// A file's card: its position in the time order.
    Item(usize),
    /// A cluster, a column's "+N" or a gap marker: its block.
    Cluster(usize),
    More(usize),
    Gap(usize),
    /// A label of the axis: the time range it names.
    Label(i64, i64),
}

/// What a painted card stands for across regroupings: an item, or a cluster's unit (level and start).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Key {
    Item(u32),
    Cluster(u8, i64),
    More(u32),
}

/// A card or marker of this frame (window coordinates): where it lands and where it is drawn (on its way there while
/// a regrouping runs), what it is, what it stands for across regroupings (markers stand for nothing), its times.
#[derive(Clone, Copy, Debug)]
struct Painted {
    rect: Rect,
    shown: Rect,
    hit: Hit,
    key: Option<Key>,
    t0: i64,
    t1: i64,
}

/// A point along the axis that a zoom keeps in place: inside a file column (by its first item), else a time.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Anchor {
    Time(i64),
    Column { pos: u32, frac: f32 },
}

/// Where the parts of the view are (window coordinates), and the axis direction.
#[derive(Clone, Copy, Debug, Default)]
struct Frame {
    area: Rect,
    /// Where the cards go.
    band: Rect,
    axis: Rect,
    overview: Option<Rect>,
    vertical: bool,
}

impl Frame {
    fn new(area: Rect, vertical: bool, overview: bool) -> Frame {
        let bar = super::scroll::BAR;
        let strip = if overview { tm::OVERVIEW } else { 0.0 };
        if vertical {
            let axis = Rect::from_min_max(area.min, v2(area.left() + tm::AXIS_WIDTH, area.bottom()));
            let right = (area.right() - bar - strip).max(axis.right() + 1.0);
            let band = Rect::from_min_max(v2(axis.right(), area.top()), v2(right, area.bottom()));
            let overview = overview
                .then(|| Rect::from_min_max(v2(right, area.top() + 4.0), v2(area.right() - bar, area.bottom() - 4.0)));
            Frame { area, band, axis, overview, vertical }
        } else {
            let axis = Rect::from_min_max(area.min, v2(area.right(), area.top() + 3.0 * tm::AXIS_ROW + 6.0));
            let bottom = (area.bottom() - bar - strip).max(axis.bottom() + 1.0);
            let band = Rect::from_min_max(v2(area.left(), axis.bottom()), v2(area.right(), bottom));
            let overview = overview.then(|| {
                Rect::from_min_max(v2(area.left() + 4.0, bottom), v2(area.right() - 4.0, area.bottom() - bar))
            });
            Frame { area, band, axis, overview, vertical }
        }
    }

    /// The view's length along the axis and its room across it.
    fn along(&self) -> f32 {
        if self.vertical { self.band.height() } else { self.band.width() }
    }

    fn across(&self) -> f32 {
        if self.vertical { self.band.width() } else { self.band.height() }
    }

    /// A card's size along and across the axis.
    fn card(&self) -> (f32, f32) {
        if self.vertical { (tm::ITEM_H, tm::ITEM_W) } else { (tm::ITEM_W, tm::ITEM_H) }
    }

    /// Screen coordinate along the axis of layout position `a` (layout of `length`, scrolled by `off`).
    fn screen_along(&self, a: f32, off: f32, length: f32) -> f32 {
        if self.vertical {
            self.band.top() + tm::PAD + (length - a) - off
        } else {
            self.band.left() + tm::PAD + a - off
        }
    }

    /// Layout position along the axis of window point `p`.
    fn along_at(&self, p: V2, off: f32, length: f32) -> f32 {
        if self.vertical {
            length - (p.y - self.band.top() - tm::PAD + off)
        } else {
            p.x - self.band.left() - tm::PAD + off
        }
    }

    /// Distance of window point `p` across the axis from the band's start.
    fn across_at(&self, p: V2) -> f32 {
        if self.vertical { p.x - self.band.left() - tm::SPACING } else { p.y - self.band.top() - tm::SPACING }
    }

    /// The window rectangle of layout range `a0..a1` along and `c0..c1` across.
    fn rect(&self, (a0, a1): (f32, f32), (c0, c1): (f32, f32), off: f32, length: f32) -> Rect {
        let (s0, s1) = (self.screen_along(a0, off, length), self.screen_along(a1, off, length));
        if self.vertical {
            let x = self.band.left() + tm::SPACING;
            Rect::from_min_max(v2(x + c0, s0.min(s1)), v2(x + c1, s0.max(s1)))
        } else {
            let y = self.band.top() + tm::SPACING;
            Rect::from_min_max(v2(s0.min(s1), y + c0), v2(s0.max(s1), y + c1))
        }
    }
}

/// A move of the zoom: from and to (pixels per second), keeping `anchor` on its way from screen coordinate
/// `from_s` to `to_s` along the axis.
#[derive(Clone, Copy)]
struct Motion {
    from: f64,
    to: f64,
    start: f64,
    duration: f32,
    anchor: Anchor,
    from_s: f32,
    to_s: f32,
}

impl Motion {
    /// (zoom, anchor's screen coordinate, done) at time `now`.
    fn at(&self, now: f64) -> (f64, f32, bool) {
        let t = if self.duration <= 0.0 { 1.0 } else { (((now - self.start) as f32) / self.duration).clamp(0.0, 1.0) };
        let k = 1.0 - (1.0 - t).powi(3);
        let zoom = (self.from.ln() + (self.to.ln() - self.from.ln()) * f64::from(k)).exp();
        (zoom, self.from_s + (self.to_s - self.from_s) * k, t >= 1.0)
    }
}

#[derive(Default)]
pub(super) struct Timeline {
    built: Option<BuildKey>,
    /// Counts the builds of the order (a press is void once the items were ordered anew).
    generation: u64,
    /// The rows of the shown items in time order, the items in that order, each row's position in it.
    order: Vec<u32>,
    by_time: Vec<u32>,
    position: Vec<u32>,
    /// Scratch: the time of each row.
    times: Vec<i64>,
    groups: Groups,
    layout: Layout,
    /// What the layout was last built for (zoom, sizes, generation) and its placements so far.
    laid: Option<(f64, Params, u64)>,
    placed: u64,
    /// The layout that fits the whole range into the overview strip.
    fit: Layout,
    zoom: f64,
    /// The zoom's range (whole range in view .. files readable) and what it was found for.
    limits: (f64, f64),
    limits_for: Option<(u64, Params, f32)>,
    motion: Option<Motion>,
    frame: Frame,
    date: DateField,
    /// The folder whose remembered spot was applied.
    spot_for: Option<PathBuf>,
    painted: Vec<Painted>,
    /// The axis labels of the last frame: hot rectangle and the time range each names.
    labels: Vec<(Rect, i64, i64)>,
    regroup: motion::Regroup,
    scroll: motion::Scroll,
    hovered: Option<Hit>,
    hover: hover::HoverState,
    input: input::InputState,
    /// The cursor item the view last scrolled to.
    followed: Option<u32>,
    nav: goto::NavState,
    overview: overview::OverviewState,
    scan: scan::ScanState,
    /// The folders' contents (count, newest pictures for the mosaic) and each folder item's node in it.
    folders: Option<Arc<filemar_core::scape::scan::Tree>>,
    folder_nodes: HashMap<u32, u32>,
}

impl Timeline {
    /// The along-axis scroll offset of `list`.
    fn offset(&self, scroll: &super::scroll::ScrollState) -> f32 {
        if self.frame.vertical { scroll.offset.y } else { scroll.offset.x }
    }

    fn params(&self) -> Params {
        let (along, across) = self.frame.card();
        let pitch = along + tm::SPACING;
        let room = self.frame.across() - 2.0 * tm::SPACING - tm::BADGE_HEIGHT - tm::SPACING;
        let lanes = ((room + tm::SPACING) / (across + tm::SPACING)).floor().clamp(1.0, tm::MAX_LANES as f32) as u32;
        Params {
            pitch,
            lanes,
            cluster: tm::CLUSTER_COLUMNS * pitch,
            cluster_max: tm::CLUSTER_MAX_COLUMNS * pitch,
            gap: tm::GAP,
            spread: tm::SPREAD,
            undated_gap: tm::UNDATED_GAP,
        }
    }

    /// The card of item at lane `lane` of the column `x0..x1`, and a cluster's card over `x0..x1` (layout
    /// coordinates along, across).
    fn item_extent(&self, x0: f32, x1: f32, lane: u32) -> ((f32, f32), (f32, f32)) {
        let across = self.frame.card().1;
        let c0 = lane as f32 * (across + tm::SPACING);
        ((x0 + tm::SPACING / 2.0, x1 - tm::SPACING / 2.0), (c0, c0 + across))
    }

    fn cluster_extent(&self, x0: f32, x1: f32, lanes: u32) -> ((f32, f32), (f32, f32)) {
        let across = self.frame.card().1;
        let n = lanes.clamp(1, tm::CLUSTER_LANES) as f32;
        ((x0 + tm::SPACING / 2.0, x1 - tm::SPACING / 2.0), (0.0, n * (across + tm::SPACING) - tm::SPACING))
    }

    /// The anchor at layout position `a`.
    fn anchor_at(&self, a: f32) -> Anchor {
        let l = &self.layout;
        match l.block_at(a).map(|i| l.blocks[i]) {
            Some(b) if matches!(b.kind, BlockKind::Column { .. }) && b.x1 > b.x0 => {
                Anchor::Column { pos: b.first, frac: ((a - b.x0) / (b.x1 - b.x0)).clamp(0.0, 1.0) }
            }
            _ => Anchor::Time(l.time_at(a)),
        }
    }

    /// The layout position of `anchor` now.
    fn along_of(&self, anchor: Anchor) -> f32 {
        let l = &self.layout;
        match anchor {
            Anchor::Column { pos, frac } => match l.block_of(pos as usize).map(|i| l.blocks[i]) {
                Some(b) => b.x0 + (b.x1 - b.x0) * frac,
                None => 0.0,
            },
            Anchor::Time(t) => l.x_of(t),
        }
    }

    /// Where the view is now: zoom and the time in its middle.
    fn spot(&self, off: f32) -> Spot {
        let f = &self.frame;
        let mid = if f.vertical { f.band.center().y } else { f.band.center().x };
        let a = if f.vertical {
            self.layout.length - (mid - f.band.top() - tm::PAD + off)
        } else {
            mid - f.band.left() - tm::PAD + off
        };
        Spot { zoom: self.zoom, at: self.layout.time_at(a) }
    }

    /// Screen coordinate along the axis of the view's middle.
    fn middle(&self) -> f32 {
        if self.frame.vertical { self.frame.band.center().y } else { self.frame.band.center().x }
    }

    /// The along-axis screen coordinate of window point `p`.
    fn along_screen(&self, p: V2) -> f32 {
        if self.frame.vertical { p.y } else { p.x }
    }
}

impl FileList {
    pub fn is_timeline(&self) -> bool {
        self.mode == ViewMode::Timeline
    }

    /// The along-axis scroll offset.
    fn timeline_offset(&self) -> f32 {
        self.timeline.offset(&self.scroll)
    }

    fn set_timeline_offset(&mut self, off: f32) {
        if self.timeline.frame.vertical {
            self.scroll.offset.y = off;
        } else {
            self.scroll.offset.x = off;
        }
    }

    /// Scrolls so that layout position `a` is at screen coordinate `s` along the axis.
    fn timeline_place(&mut self, a: f32, s: f32) {
        let tl = &self.timeline;
        let current = tl.frame.screen_along(a, 0.0, tl.layout.length);
        self.set_timeline_offset(current - s);
    }

    /// Moves the zoom to `zoom`, keeping `anchor` on its way from screen coordinate `from_s` to `to_s`.
    fn timeline_zoom_to(
        &mut self,
        zoom: f64,
        anchor: Anchor,
        (from_s, to_s): (f32, f32),
        duration: f32,
        cx: &gpui::App,
    ) {
        let duration = crate::anim::duration(duration, &crate::shared::Shared::get(cx).settings);
        let start = crate::anim::now();
        let tl = &mut self.timeline;
        let from = tl.motion.map_or(tl.zoom, |m| m.at(start).0);
        let (lo, hi) = tl.limits;
        let to = zoom.clamp(lo.min(hi), hi);
        tl.motion = Some(Motion { from, to, start, duration, anchor, from_s, to_s });
        tl.scroll.stop();
    }

    /// Ctrl+wheel, pinch and the zoom keys: the scale grows (`factor` > 1) or shrinks around screen point `p`.
    fn timeline_zoom_at(&mut self, factor: f64, p: V2, cx: &mut Context<Self>) {
        let tl = &self.timeline;
        let s = tl.along_screen(p);
        let off = tl.offset(&self.scroll);
        let anchor = tl.anchor_at(tl.frame.along_at(p, off, tl.layout.length));
        let target = tl.motion.map_or(tl.zoom, |m| m.to) * factor;
        self.timeline_zoom_to(target, anchor, (s, s), tm::ZOOM_DURATION, cx);
        cx.notify();
    }

    /// One zoom step around the middle of the view (Ctrl+Plus, Ctrl+Minus, + and -).
    pub(super) fn timeline_zoom(&mut self, larger: bool, cx: &mut Context<Self>) {
        let factor = if larger { tm::ZOOM_STEP } else { 1.0 / tm::ZOOM_STEP };
        let mid = self.timeline.frame.band.center();
        self.timeline_zoom_at(factor, mid, cx);
    }

    /// Zooms so that the items of `from..=to` fill the view, their middle moving to the view's middle.
    fn timeline_fit_range(&mut self, from: i64, to: i64, cx: &mut Context<Self>) {
        let tl = &mut self.timeline;
        let room = (tl.frame.along() - 2.0 * tm::PAD) * tm::FIT_SHARE;
        let params = tl.params();
        let zoom = tl.layout.range_zoom(&tl.groups, &params, (from, to), room, tl.limits);
        let mid_t = from + (to - from) / 2;
        let off = tl.offset(&self.scroll);
        let s = tl.frame.screen_along(tl.layout.x_of(mid_t), off, tl.layout.length);
        let target = tl.middle();
        self.timeline_remember_jump();
        self.timeline_zoom_to(zoom, Anchor::Time(mid_t), (s, target), tm::JUMP_DURATION, cx);
        cx.notify();
    }

    /// Moves the view (animated, same zoom) so that time `t` is in its middle.
    fn timeline_center_on(&mut self, t: i64, cx: &mut Context<Self>) {
        let tl = &self.timeline;
        let off = tl.offset(&self.scroll);
        let s = tl.frame.screen_along(tl.layout.x_of(t), off, tl.layout.length);
        let (zoom, target) = (tl.motion.map_or(tl.zoom, |m| m.to), tl.middle());
        self.timeline_remember_jump();
        self.timeline_zoom_to(zoom, Anchor::Time(t), (s, target), tm::JUMP_DURATION, cx);
        cx.notify();
    }

    /// Moves the view to today (T).
    pub fn timeline_today(&mut self, cx: &mut Context<Self>) {
        if self.is_timeline() {
            self.timeline_center_on(filemar_core::datetime::now(), cx);
        }
    }

    /// The item at position `pos` of the time order.
    fn timeline_item(&self, pos: usize) -> u32 {
        self.timeline.by_time[pos]
    }

    /// The position in the time order of `item`.
    fn timeline_pos_of(&self, item: u32) -> Option<usize> {
        let row = super::selection::row_of(&self.view, item)?;
        self.timeline.position.get(row).map(|&p| p as usize)
    }

    /// The row of the single item under window point `p` (drop targets): a file's card, not a cluster.
    pub(super) fn timeline_row_at(&self, p: V2) -> Option<usize> {
        let current = self.timeline.built.is_some_and(|k| k.0 == self.view_version && k.1 == self.load_generation);
        match self.timeline_hit(p) {
            Some(Hit::Item(pos)) if current => self.timeline.order.get(pos).map(|&row| row as usize),
            _ => None,
        }
    }

    /// What lies under window point `p` in the last frame.
    fn timeline_hit(&self, p: V2) -> Option<Hit> {
        let tl = &self.timeline;
        if !tl.frame.area.contains(p) || tl.frame.overview.is_some_and(|r| r.contains(p)) {
            return None;
        }
        if tl.frame.axis.contains(p) {
            return axis::label_at(&self.timeline, p);
        }
        // The topmost card is the last one painted.
        tl.painted.iter().rev().find(|c| c.rect.contains(p)).map(|c| c.hit)
    }

    /// Where the rename field goes in the timeline: over the name of the item's card.
    pub(super) fn timeline_rename_rect(&self, item: u32, height: f32) -> Option<Rect> {
        let card = self.timeline.painted.iter().find(|c| c.key == Some(Key::Item(item)))?.rect;
        let top = card.bottom() - tm::CARD_PAD - 2.0 * height;
        let w = card.width().max(2.0 * tm::ITEM_W) - 4.0;
        let r = Rect::from_min_size(v2(card.left() + 2.0, top), v2(w, height));
        self.timeline.frame.band.contains(r.center()).then_some(r)
    }

    /// The date the timeline shows (`None` outside the timeline).
    pub fn timeline_date(&self) -> Option<DateField> {
        self.is_timeline().then_some(self.look.timeline.date)
    }

    /// Shows `date` on the timeline (remembered for the folder).
    pub fn set_timeline_date(&mut self, date: DateField, cx: &mut Context<Self>) {
        self.edit_look(cx, |l| l.timeline.date = date);
        cx.notify();
    }

    /// Whether the timeline runs top to bottom (`None` outside the timeline).
    pub fn timeline_vertical(&self) -> Option<bool> {
        self.is_timeline().then_some(self.look.timeline.vertical)
    }

    /// Turns the timeline (remembered for the folder), keeping the time in the middle of the view.
    pub fn toggle_timeline_vertical(&mut self, cx: &mut Context<Self>) {
        let vertical = !self.look.timeline.vertical;
        self.edit_look(cx, |l| l.timeline.vertical = vertical);
        cx.notify();
    }
}

//! The timeline view of the list (`ViewMode::Timeline`, layout in core `timeline`): the shown items as cards on
//! one horizontal time lane, oldest left, newest right, at the time of the sorted date column (else the modified
//! time). Cards that do not fit next to each other become stacks, which fan out on hover and are zoomed into on
//! click. The unit switch at the top left offers the units that fit the folder's time span (remembered per folder);
//! Ctrl+wheel scales lane and cards smoothly around the pointer. Items are the list's own, so selection, commands,
//! context menu and drags work as in every view ([`input`] for mouse and keys, [`paint`] and [`card`] for a frame,
//! [`scan`] for the folders' counts and mosaics).

mod card;
mod input;
mod paint;
mod scan;

use super::FileList;
use super::geom::{Rect, V2, v2};
use super::layout::Layout;
use crate::anim::Anim;
use crate::shared::Shared;
use crate::theme::timeline as tm;
use filemar_core::listing::sort::SortKey;
use filemar_core::scape::scan::Tree;
use filemar_core::settings::ViewMode;
use filemar_core::timeline::lane::{Lane, Scale};
use filemar_core::timeline::{self, TimeUnit};
use gpui::Context;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// What the lane is built from: view version, load generation, content version and the date shown.
type BuildKey = (u64, u64, u64, SortKey);

/// What lies under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    /// A card or stack: its entry on the lane.
    Entry(usize),
    /// A card of the fanned out stack: its position in the lane's order.
    Fanned(usize),
    /// A label of the axis: the time range it names.
    Label(i64, i64),
    Switch(TimeUnit),
}

/// A move of the scale (zoom, a new unit, zooming into a stack): from and to (pixels per second, card height),
/// keeping time `anchor` on its way from screen position `from_x` to `to_x`.
#[derive(Clone, Copy)]
struct Zoom {
    from: (f64, f32),
    to: (f64, f32),
    start: f64,
    duration: f32,
    anchor: i64,
    from_x: f32,
    to_x: f32,
}

impl Zoom {
    /// (pixels per second, card height, anchor position, done) at time `now`.
    fn at(&self, now: f64) -> (f64, f32, f32, bool) {
        let t = if self.duration <= 0.0 { 1.0 } else { (((now - self.start) as f32) / self.duration).clamp(0.0, 1.0) };
        let k = 1.0 - (1.0 - t).powi(3);
        let per_second = (self.from.0.ln() + (self.to.0.ln() - self.from.0.ln()) * f64::from(k)).exp();
        let card = self.from.1 + (self.to.1 - self.from.1) * k;
        (per_second, card, self.from_x + (self.to_x - self.from_x) * k, t >= 1.0)
    }
}

/// The stack fanned out on hover.
#[derive(Default)]
struct Fan {
    entry: Option<usize>,
    /// 0 closed .. 1 fanned out.
    open: Anim,
    /// The fanned cards of the last paint (window coordinates) with their positions in the lane's order, and the
    /// region that keeps the fan open.
    cards: Vec<(Rect, usize)>,
    region: Rect,
}

pub(super) struct Timeline {
    lane: Lane,
    /// The items in time order (the lane's order as items).
    by_time: Vec<u32>,
    built: Option<BuildKey>,
    /// Counts the placements of the entries (a press on an entry is void once they were placed anew).
    placed: u64,
    /// Scratch: the time of each row.
    times: Vec<i64>,
    unit: TimeUnit,
    fitting: Vec<TimeUnit>,
    /// The folder and the unit the scale was set for.
    scaled_for: Option<(PathBuf, TimeUnit)>,
    per_second: f64,
    /// Card height asked for (the lane's height may give less).
    card: f32,
    zoom: Option<Zoom>,
    /// The view and the lane band of the last paint (window coordinates).
    area: Rect,
    band: Rect,
    hovered: Option<Hit>,
    fan: Fan,
    /// Axis labels and switch segments of the last paint.
    labels: Vec<(Rect, i64, i64)>,
    switch: Vec<(Rect, TimeUnit)>,
    input: input::InputState,
    /// The cursor item the view last scrolled to.
    followed: Option<u32>,
    scan: scan::ScanState,
    /// The folders' contents (count, pictures for the mosaic) and each folder item's node in it.
    folders: Option<Arc<Tree>>,
    folder_nodes: HashMap<u32, u32>,
}

impl Default for Timeline {
    fn default() -> Self {
        Timeline {
            lane: Lane::default(),
            by_time: Vec::new(),
            built: None,
            placed: 0,
            times: Vec::new(),
            unit: TimeUnit::Months,
            fitting: Vec::new(),
            scaled_for: None,
            per_second: 1.0,
            card: tm::CARD_HEIGHT,
            zoom: None,
            area: Rect::default(),
            band: Rect::default(),
            hovered: None,
            fan: Fan::default(),
            labels: Vec::new(),
            switch: Vec::new(),
            input: Default::default(),
            followed: None,
            scan: Default::default(),
            folders: None,
            folder_nodes: HashMap::new(),
        }
    }
}

impl Timeline {
    /// Card height and width in this paint: the height asked for, as far as the lane band holds it.
    fn card_size(&self) -> (f32, f32) {
        let room = self.band.height() - 2.0 * tm::CARD_PAD - tm::STACK_LAYERS as f32 * tm::STACK_OFFSET;
        let h = self.card.min(room.max(tm::CARD_MIN * 0.5));
        (h, h * tm::CARD_ASPECT)
    }

    fn pitch(&self) -> f32 {
        self.card_size().1 + tm::CARD_GAP
    }

    /// The scales the lane may take: from the whole span in the view to one minute per card.
    fn limits(&self) -> (f64, f64) {
        let finest = f64::from(self.pitch()) / tm::FINEST_SECONDS_PER_CARD;
        let (first, last) = self.lane.span();
        let room = f64::from(self.area.width() - 2.0 * tm::LANE_PAD - self.card_size().1).max(1.0);
        let coarsest = if last > first { room / (last - first) as f64 } else { finest };
        (coarsest.min(finest), finest)
    }

    /// The scale a unit starts with.
    fn unit_scale(&self, unit: TimeUnit) -> f64 {
        let (lo, hi) = self.limits();
        (f64::from(tm::UNIT_CARDS * self.pitch()) / unit.seconds()).clamp(lo, hi)
    }

    /// Screen position of lane position `x`, and back.
    fn screen_x(&self, x: f32, offset: f32) -> f32 {
        self.area.left() + tm::LANE_PAD + x - offset
    }

    fn lane_x(&self, screen: f32, offset: f32) -> f32 {
        screen - self.area.left() - tm::LANE_PAD + offset
    }

    /// The card of entry `e` on screen (the front card of a stack).
    fn card_rect(&self, e: usize, offset: f32) -> Rect {
        let (h, w) = self.card_size();
        let x = self.screen_x(self.lane.entries[e].x, offset);
        let lift = if self.lane.entries[e].is_stack() { tm::STACK_LAYERS as f32 * tm::STACK_OFFSET / 2.0 } else { 0.0 };
        Rect::from_min_size(v2(x, self.band.center().y - h / 2.0 + lift), v2(w, h))
    }

    /// Moves the scale to (`per_second`, `card`), keeping time `anchor` at screen position `from_x` on its way to
    /// `to_x`.
    #[expect(clippy::too_many_arguments)]
    fn zoom_to(
        &mut self,
        per_second: f64,
        card: f32,
        anchor: i64,
        from_x: f32,
        to_x: f32,
        duration: f32,
        cx: &gpui::App,
    ) {
        let duration = crate::anim::duration(duration, &Shared::get(cx).settings);
        let start = crate::anim::now();
        // A move under way goes on from where it is.
        let from = match self.zoom {
            Some(z) => {
                let (ps, c, _, _) = z.at(start);
                (ps, c)
            }
            None => (self.per_second, self.card),
        };
        self.zoom = Some(Zoom { from, to: (per_second, card), start, duration, anchor, from_x, to_x });
    }
}

impl FileList {
    /// The time the timeline shows for `item`: the sorted date column's, else the modified time (also where the
    /// file system records no creation time).
    fn timeline_time(&self, item: usize) -> i64 {
        let it = self.listing.item(item);
        let t = match self.sort.key {
            SortKey::Created => it.created,
            SortKey::Accessed => self.listing.accessed(item),
            SortKey::Changed => self.listing.changed(item),
            _ => it.modified,
        };
        if t > 0 { t } else { it.modified }
    }

    /// Brings the lane up to date before a frame: puts the items in time order when they changed, sets the scale
    /// for a new folder or unit, moves a running zoom on, places the cards and follows the cursor item. Returns
    /// whether the scale keeps moving (another frame is needed).
    fn timeline_sync(&mut self, cx: &mut Context<Self>) -> bool {
        self.timeline_scan();
        let source = match self.sort.key {
            k @ (SortKey::Created | SortKey::Accessed | SortKey::Changed) => k,
            _ => SortKey::Modified,
        };
        let key = (self.view_version, self.load_generation, self.content_version, source);
        if self.timeline.built != Some(key) {
            self.timeline.built = Some(key);
            let mut times = std::mem::take(&mut self.timeline.times);
            times.clear();
            times.extend(self.view.iter().map(|&i| self.timeline_time(i as usize)));
            let tl = &mut self.timeline;
            tl.lane.sort(&times);
            tl.times = times;
            tl.by_time.clear();
            tl.by_time.extend(tl.lane.order.iter().map(|&row| self.view[row as usize]));
            let (first, last) = tl.lane.span();
            tl.fitting = timeline::fitting(first, last);
            (tl.hovered, tl.fan.entry) = (None, None);
        }
        let (first, last) = self.timeline.lane.span();
        self.timeline.unit = timeline::resolve(self.look.timeline_unit, first, last);
        let unit = self.timeline.unit;
        let offset = self.scroll.offset.x;
        match &self.timeline.scaled_for {
            Some((folder, u)) if *folder == self.folder && *u == unit => {}
            Some((folder, _)) if *folder == self.folder && self.is_loading() => {
                // The unit that fits changes while the items stream in: no move to follow.
                let tl = &mut self.timeline;
                tl.per_second = tl.unit_scale(unit);
                tl.scaled_for = Some((self.folder.clone(), unit));
            }
            Some((folder, _)) if *folder == self.folder => {
                // Another unit: the lane moves to its scale around the middle of the view.
                let tl = &self.timeline;
                let mid = tl.area.center().x;
                let anchor = tl.lane.time_at(tl.lane_x(mid, offset), tl.per_second);
                let (to, card) = (tl.unit_scale(unit), tl.card);
                self.timeline.zoom_to(to, card, anchor, mid, mid, tm::FOCUS_DURATION, cx);
                self.timeline.scaled_for = Some((self.folder.clone(), unit));
            }
            _ => {
                let tl = &mut self.timeline;
                tl.zoom = None;
                tl.per_second = tl.unit_scale(unit);
                tl.scaled_for = Some((self.folder.clone(), unit));
                tl.followed = None;
                // A new folder opens at its newest items unless an item is to be shown.
                if self.sel.cursor.is_none() {
                    self.scroll.offset.x = f32::MAX;
                }
            }
        }
        let moving = self.timeline_step();
        let tl = &mut self.timeline;
        let (lo, hi) = tl.limits();
        tl.per_second = tl.per_second.clamp(lo, hi);
        if tl.lane.place(Scale { per_second: tl.per_second, card: tl.card_size().1, gap: tm::CARD_GAP }) {
            // Entries are numbered anew: a fan or a hover of the old ones would name others.
            (tl.hovered, tl.fan.entry) = (None, None);
            tl.placed += 1;
        }
        self.timeline_follow();
        self.layout = Layout::Grid { cell: v2(1.0, 1.0), cols: 1 };
        self.scroll.to_item = None;
        moving
    }

    /// Moves a running zoom on: the scale, and the offset that keeps its anchor in place.
    fn timeline_step(&mut self) -> bool {
        let Some(z) = self.timeline.zoom else { return false };
        let (per_second, card, x, done) = z.at(crate::anim::now());
        let tl = &mut self.timeline;
        (tl.per_second, tl.card) = (per_second, card);
        if done {
            tl.zoom = None;
        }
        let lane_x = tl.lane.x_of(z.anchor, per_second);
        self.scroll.offset.x = tl.area.left() + tm::LANE_PAD + lane_x - x;
        !done
    }

    /// Scrolls the cursor item into view when it moved (keys, a selection made elsewhere).
    fn timeline_follow(&mut self) {
        if self.sel.cursor == self.timeline.followed {
            return;
        }
        self.timeline.followed = self.sel.cursor;
        let Some(e) = self.sel.cursor.and_then(|item| self.timeline_entry_of(item)) else { return };
        let tl = &self.timeline;
        let x = tl.lane.entries[e].x;
        let w = tl.card_size().1;
        let view = tl.area.width() - 2.0 * tm::LANE_PAD;
        let offset = &mut self.scroll.offset.x;
        if x < *offset {
            *offset = x;
        } else if x + w > *offset + view {
            *offset = x + w - view;
        }
    }

    /// The entry holding `item`.
    fn timeline_entry_of(&self, item: u32) -> Option<usize> {
        let row = super::selection::row_of(&self.view, item)?;
        let pos = *self.timeline.lane.position.get(row)? as usize;
        self.timeline.lane.entry_of(pos)
    }

    /// What lies under window point `p` in the last paint.
    fn timeline_hit(&self, p: V2) -> Option<Hit> {
        let tl = &self.timeline;
        if !tl.area.contains(p) {
            return None;
        }
        if let Some(&(_, u)) = tl.switch.iter().find(|(r, _)| r.contains(p)) {
            return Some(Hit::Switch(u));
        }
        if tl.fan.entry.is_some() {
            // The front card is the last one painted.
            if let Some(&(_, pos)) = tl.fan.cards.iter().rev().find(|(r, _)| r.contains(p)) {
                return Some(Hit::Fanned(pos));
            }
        }
        if let Some(&(_, from, to)) = tl.labels.iter().find(|(r, ..)| r.contains(p)) {
            return Some(Hit::Label(from, to));
        }
        let offset = self.scroll.offset.x;
        let e = tl.lane.entry_at(tl.lane_x(p.x, offset))?;
        tl.card_rect(e, offset).contains(p).then_some(Hit::Entry(e))
    }

    /// The row of the single item under window point `p` (drop targets): a card or a fanned card, not a stack.
    pub(super) fn timeline_row_at(&self, p: V2) -> Option<usize> {
        let built = self.timeline.built.is_some_and(|k| k.0 == self.view_version && k.1 == self.load_generation);
        if !built {
            return None;
        }
        let pos = match self.timeline_hit(p)? {
            Hit::Fanned(pos) => pos,
            Hit::Entry(e) if !self.timeline.lane.entries[e].is_stack() => self.timeline.lane.entries[e].first as usize,
            _ => return None,
        };
        self.timeline.lane.order.get(pos).map(|&row| row as usize)
    }

    /// Where the rename field goes in the timeline: over the name of a card that is no stack.
    pub(super) fn timeline_rename_rect(&self, item: u32, height: f32) -> Option<Rect> {
        let e = self.timeline_entry_of(item)?;
        if self.timeline.lane.entries[e].is_stack() {
            return None;
        }
        let card = self.timeline.card_rect(e, self.scroll.offset.x);
        let top = card.bottom() - tm::CARD_PAD - 2.0 * height;
        let r = Rect::from_min_size(v2(card.left() + 2.0, top), v2(card.width().max(tm::CARD_MIN * 2.0) - 4.0, height));
        self.timeline.area.contains(r.center()).then_some(r)
    }

    /// Ctrl+wheel and the zoom commands: lane and cards grow (`factor` > 1) or shrink around screen position `x`.
    fn timeline_zoom_at(&mut self, factor: f64, x: f32, cx: &mut Context<Self>) {
        let offset = self.scroll.offset.x;
        let tl = &self.timeline;
        let (to_ps, to_card) = match tl.zoom {
            Some(z) => z.to,
            None => (tl.per_second, tl.card),
        };
        let card = (to_card * factor as f32).clamp(tm::CARD_MIN, tm::CARD_MAX);
        let (lo, _) = tl.limits();
        // The finest scale of the new card size (one minute per card).
        let hi = f64::from(card * tm::CARD_ASPECT + tm::CARD_GAP) / tm::FINEST_SECONDS_PER_CARD;
        let per_second = (to_ps * factor).clamp(lo.min(hi), hi);
        let anchor = tl.lane.time_at(tl.lane_x(x, offset), tl.per_second);
        self.timeline.zoom_to(per_second, card, anchor, x, x, tm::ZOOM_DURATION, cx);
        cx.notify();
    }

    /// One zoom step around the middle of the view (Ctrl+Plus, Ctrl+Minus).
    pub(super) fn timeline_zoom(&mut self, larger: bool, cx: &mut Context<Self>) {
        let factor = if larger { tm::ZOOM_STEP } else { 1.0 / tm::ZOOM_STEP };
        let mid = self.timeline.area.center().x;
        self.timeline_zoom_at(factor, mid, cx);
    }

    /// Zooms into stack `e` so its items spread over the middle of the view.
    fn timeline_open_stack(&mut self, e: usize, cx: &mut Context<Self>) {
        let offset = self.scroll.offset.x;
        let tl = &self.timeline;
        let entry = tl.lane.entries[e];
        let (first, last) = (tl.lane.times[entry.first as usize], tl.lane.times[entry.positions().end - 1]);
        let needed = (entry.count as f32 * tl.pitch()).min(tl.area.width() * tm::FOCUS_SHARE);
        let (_, hi) = tl.limits();
        let per_second = if last > first { (f64::from(needed) / (last - first) as f64).min(hi) } else { hi };
        let anchor = first + (last - first) / 2;
        let from_x = tl.screen_x(tl.lane.x_of(anchor, tl.per_second), offset);
        let (card, mid) = (tl.card, tl.area.center().x);
        self.timeline.zoom_to(per_second.max(tl.per_second), card, anchor, from_x, mid, tm::FOCUS_DURATION, cx);
        cx.notify();
    }

    pub(super) fn is_timeline(&self) -> bool {
        self.mode == ViewMode::Timeline
    }

    /// The units the timeline offers for the shown items (empty outside the timeline).
    pub fn timeline_units(&self) -> &[TimeUnit] {
        if self.is_timeline() { &self.timeline.fitting } else { &[] }
    }

    /// The unit the timeline shows (`None` outside the timeline).
    pub fn timeline_unit(&self) -> Option<TimeUnit> {
        self.is_timeline().then_some(self.timeline.unit)
    }

    /// Shows the timeline in `unit` (remembered for the folder).
    pub fn set_timeline_unit(&mut self, unit: TimeUnit, cx: &mut Context<Self>) {
        self.look.timeline_unit = Some(unit);
        self.edit_look(cx, |l| l.timeline_unit = Some(unit));
        cx.notify();
    }
}

//! Bringing the timeline up to date before a frame: the items in time order with their calendar groups (when the
//! items or the date shown changed), the zoom's range for the view's size, the remembered spot of a folder entered,
//! a running zoom, the layout for the current zoom (a regrouping starts the move of the cards), and the view kept
//! in place over all of it: live changes and a turned axis keep the time in the middle, a zoom its anchor.

use super::super::FileList;
use super::super::layout::Layout as ListLayout;
use super::{Anchor, Frame};
use crate::shared::Shared;
use crate::theme::timeline as tm;
use filemar_core::scape::class::FileClass;
use filemar_core::timeline::calendar;
use filemar_core::timeline::groups;
use filemar_core::timeline::layout::{BlockKind, Params};
use filemar_core::timeline::{DateField, Kind};
use gpui::Context;

impl FileList {
    /// The time the timeline shows for `item`: the chosen date, else the modified time where the file system keeps
    /// no such date.
    fn timeline_time(&self, item: usize, date: DateField) -> i64 {
        let it = self.listing.item(item);
        let t = match date {
            DateField::Modified => it.modified,
            DateField::Created => it.created,
            DateField::Accessed => self.listing.accessed(item),
            DateField::Changed => self.listing.changed(item),
        };
        if t != 0 { t } else { it.modified }
    }

    /// What a card counts the item as, and whether it has a picture (a thumbnail or a folder's mosaic).
    fn timeline_kind(&self, item: usize) -> (Kind, bool) {
        if self.listing.item(item).is_dir() {
            return (Kind::Folder, false);
        }
        let ext = self.listing.ext(item);
        let class = FileClass::of(ext);
        let picture = matches!(class, FileClass::Image | FileClass::Video) || ext.eq_ignore_ascii_case("pdf");
        (Kind::of_class(class), picture)
    }

    /// Puts the shown items in time order and builds their calendar groups.
    fn timeline_build(&mut self, date: DateField) {
        let mut times = std::mem::take(&mut self.timeline.times);
        times.clear();
        times.extend(self.view.iter().map(|&i| self.timeline_time(i as usize, date)));
        let mut order = std::mem::take(&mut self.timeline.order);
        let undated = groups::order(&times, filemar_core::datetime::now(), &mut order);
        let mut by_time = std::mem::take(&mut self.timeline.by_time);
        by_time.clear();
        by_time.extend(order.iter().map(|&row| self.view[row as usize]));
        let kinds: Vec<(Kind, bool)> = by_time.iter().map(|&i| self.timeline_kind(i as usize)).collect();
        let tl = &mut self.timeline;
        tl.position.clear();
        tl.position.resize(times.len(), 0);
        for (pos, &row) in order.iter().enumerate() {
            tl.position[row as usize] = pos as u32;
        }
        let items = order.iter().zip(kinds).map(|(&row, (kind, picture))| (times[row as usize], kind, picture));
        tl.groups.build(items, undated, calendar::week_start());
        tl.layout.reset(&tl.groups);
        tl.fit.reset(&tl.groups);
        (tl.order, tl.by_time, tl.times, tl.date) = (order, by_time, times, date);
        tl.generation += 1;
        (tl.laid, tl.limits_for, tl.hovered) = (None, None, None);
        tl.overview.invalidate();
    }

    /// The zoom's range: from the whole range in view to the finest slots readable.
    fn timeline_limits(&mut self, params: Params) {
        let tl = &mut self.timeline;
        let room = tl.frame.along() - 2.0 * tm::PAD;
        let key = (tl.generation, params, room);
        if tl.limits_for == Some(key) {
            return;
        }
        let hi = f64::from(tm::FINEST_COLUMNS_PER_MINUTE * params.pitch) / 60.0;
        let lo = tl.fit.fit_zoom(&tl.groups, &params, room, tm::COARSEST, hi);
        tl.limits = (lo.min(hi), hi);
        tl.limits_for = Some(key);
    }

    /// Brings the timeline up to date before a frame in `area`; returns whether it keeps moving.
    pub(super) fn timeline_sync(
        &mut self,
        area: super::super::geom::Rect,
        overview: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        self.timeline_scan();
        let look = self.look.timeline;
        let tl = &self.timeline;
        let turned = tl.laid.is_some() && tl.frame.vertical != look.vertical;
        // A turned axis keeps the time in the middle; the other axis starts at its beginning.
        let mut keep = turned.then(|| tl.spot(tl.offset(&self.scroll)).at);
        let off = tl.offset(&self.scroll);
        let same_folder = tl.spot_for.as_deref() == Some(self.folder.as_path());
        self.timeline.frame = Frame::new(area, look.vertical, overview);
        if turned {
            self.scroll.offset = super::super::geom::V2::ZERO;
        }
        let key = (self.view_version, self.load_generation, self.content_version, look.date);
        if self.timeline.built != Some(key) {
            // Live changes and filters keep the time in the middle.
            if same_folder && keep.is_none() && self.timeline.laid.is_some() {
                keep = Some(self.timeline.spot(off).at);
            }
            self.timeline.built = Some(key);
            self.timeline_build(look.date);
        }
        let params = self.timeline.params();
        self.timeline_limits(params);
        if !same_folder {
            let tl = &mut self.timeline;
            (tl.zoom, tl.motion) = (tl.limits.0, None);
            keep = None;
            self.set_timeline_offset(0.0);
            // The remembered spot once the folder is read; until then the whole range.
            if !self.is_loading() {
                if let Some(spot) = look.spot {
                    self.timeline.zoom = spot.zoom;
                    keep = Some(spot.at);
                }
                let tl = &mut self.timeline;
                tl.spot_for = Some(self.folder.clone());
                tl.followed = self.sel.cursor;
                tl.nav.clear();
            }
        }
        let now = crate::anim::now();
        let tl = &mut self.timeline;
        let mut place = keep.map(|t| (Anchor::Time(t), tl.middle()));
        let mut moving = false;
        if let Some(m) = tl.motion {
            let (zoom, s, done) = m.at(now);
            tl.zoom = zoom;
            place = Some((m.anchor, s));
            if done {
                tl.motion = None;
            }
            moving = !done;
        }
        let (lo, hi) = tl.limits;
        tl.zoom = tl.zoom.clamp(lo, hi);
        if tl.laid != Some((tl.zoom, params, tl.generation)) {
            let shape = tl.layout.shape;
            let today = Some(filemar_core::datetime::now());
            tl.layout.build(&tl.groups, tl.zoom, &params, today);
            if tl.layout.shape != shape {
                tl.placed += 1;
                tl.hovered = None;
                let duration = crate::anim::duration(tm::REGROUP_DURATION, &Shared::get(cx).settings);
                tl.regroup.start(&tl.painted, now, duration);
            }
            tl.laid = Some((tl.zoom, params, tl.generation));
        }
        if let Some((anchor, s)) = place {
            let a = self.timeline.along_of(anchor);
            self.timeline_place(a, s);
        }
        moving |= self.timeline_scroll_step();
        self.timeline_follow();
        self.timeline_spot_changed(cx);
        self.layout = ListLayout::Grid { cell: super::super::geom::v2(1.0, 1.0), cols: 1 };
        self.scroll.to_item = None;
        moving
    }

    /// The layout range along the axis that the view shows (with a card's room beyond each end).
    pub(super) fn timeline_visible(&self) -> (f32, f32) {
        let tl = &self.timeline;
        let (f, off, len) = (&tl.frame, tl.offset(&self.scroll), tl.layout.length);
        let (a, b) = (f.band.min, f.band.max);
        let (x0, x1) = (f.along_at(a, off, len), f.along_at(b, off, len));
        let margin = f.card().0 * 2.0;
        (x0.min(x1) - margin, x0.max(x1) + margin)
    }

    /// Scrolls the cursor item into view when it moved (keys, a selection made elsewhere).
    fn timeline_follow(&mut self) {
        if self.sel.cursor == self.timeline.followed {
            return;
        }
        self.timeline.followed = self.sel.cursor;
        let Some(pos) = self.sel.cursor.and_then(|item| self.timeline_pos_of(item)) else { return };
        let tl = &self.timeline;
        let Some(b) = tl.layout.block_of(pos).map(|i| tl.layout.blocks[i]) else { return };
        let (off, len, f) = (tl.offset(&self.scroll), tl.layout.length, tl.frame);
        let (s0, s1) = (f.screen_along(b.x0, off, len), f.screen_along(b.x1, off, len));
        let (lo, hi) = (s0.min(s1), s0.max(s1));
        let (start, end) = if f.vertical { (f.band.top(), f.band.bottom()) } else { (f.band.left(), f.band.right()) };
        let shift = if lo < start + tm::PAD {
            lo - start - tm::PAD
        } else if hi > end - tm::PAD {
            (hi - end + tm::PAD).min(lo - start - tm::PAD)
        } else {
            return;
        };
        self.set_timeline_offset(off + shift);
    }

    /// Whether `item` stands in the timeline as a card of its own (not inside a cluster or behind "+N").
    pub(super) fn timeline_shown(&self, pos: usize) -> Option<(usize, u32)> {
        let l = &self.timeline.layout;
        let i = l.block_of(pos)?;
        let b = l.blocks[i];
        match b.kind {
            BlockKind::Column { shown } => {
                let lane = (pos - b.first as usize) as u32;
                (lane < shown).then_some((i, lane))
            }
            _ => None,
        }
    }
}

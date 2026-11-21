//! One frame of the timeline: the axis with its rows, year lines, gap labels and "today"; the gap markers across
//! the band; the cards in view (moving while a regrouping runs, old ones fading into their successors); the band
//! being dragged; the overview strip, the header naming the date shown, the hover tooltip and the scroll bar. Only
//! what is in view is touched: the visible blocks come from binary searches in the layout.

use super::super::FileList;
use super::super::geom::{Rect, V2, v2};
use super::super::paint::IconCtx;
use super::super::text::{Align, Painter, Size, faded};
use super::card::{self, CardState};
use super::motion::lerp;
use super::{Hit, Key, Painted};
use crate::icons::Icons;
use crate::shared::Shared;
use crate::theme::timeline as tm;
use filemar_core::i18n::t;
use filemar_core::timeline::layout::BlockKind;
use gpui::{BorrowAppContext as _, Bounds, Context, Hitbox, Pixels, Window};

impl FileList {
    pub(in crate::list) fn paint_timeline(
        &mut self,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let area = Rect::from_bounds(bounds);
        (self.body, self.origin) = (area, area.min);
        if let Some(to) = self.scroll.reset_to.take() {
            self.scroll.offset = to;
        }
        let overview = Shared::get(cx).settings.timeline_overview;
        let mut moving = self.timeline_sync(area, overview, cx);
        let tl = &self.timeline;
        let len = tl.layout.length + 2.0 * tm::PAD;
        let content = if tl.frame.vertical { v2(area.width(), len) } else { v2(len, area.height()) };
        self.scroll.update(content, area.size());
        let pointer = V2::from_point(window.mouse_position());
        self.pointer.pos = pointer;
        moving |= self.timeline_drag_scroll();
        let now = crate::anim::now();
        self.timeline.regroup.clear_if_done(now);
        self.timeline_collect(now);
        moving |= self.timeline.regroup.progress(now).is_some();
        moving |= self.timeline_hover(hitbox.is_hovered(window), pointer, cx);
        self.timeline_overview_prepare();
        let (scale, thumbnails) = (window.scale_factor(), Shared::get(cx).settings.show_thumbnails);
        let this = cx.entity().downgrade();
        Icons::ensure(cx);
        cx.update_global::<Icons, _>(|icons, cx| {
            if self.icon_generation.1 != self.load_generation {
                self.icon_generation = (icons.new_folder(self.icon_generation.0), self.load_generation);
            }
            icons.drop_evicted(window, cx);
            let mut pt = Painter::new(window, cx);
            let mut ic = IconCtx { icons, scale, thumbnails, palette: self.palette };
            let mut buf = std::mem::take(&mut self.buf);
            pt.clipped(area, |pt| {
                self.timeline_paint_axis(pt, &mut buf);
                self.paint_gaps(pt);
                let band = self.timeline.frame.band;
                pt.clipped(band, |pt| {
                    self.paint_cards(pt, &mut ic, now, &mut buf);
                    self.paint_selection_band(pt);
                });
                self.timeline_paint_overview(pt);
                self.paint_header(pt);
                self.timeline_paint_hover(pt, &mut ic, &mut buf);
                self.empty_message(pt, band);
                self.scroll.paint(pt, area, pointer, self.palette);
            });
            self.buf = buf;
            if ic.icons.take_missed() {
                ic.icons.wait(this.clone());
            }
        });
        if moving {
            crate::anim::request_frame(window, cx);
        }
        super::input::listen(this, hitbox, window);
    }

    /// The cards and markers in view with their places in this frame (where they land) and where they are drawn
    /// (on their way there while a regrouping runs).
    fn timeline_collect(&mut self, now: f64) {
        let mut painted = std::mem::take(&mut self.timeline.painted);
        painted.clear();
        let (x0, x1) = self.timeline_visible();
        let tl = &self.timeline;
        let (f, off, len) = (tl.frame, tl.offset(&self.scroll), tl.layout.length);
        let k = tl.regroup.progress(now);
        let lanes = tl.laid.map_or(1, |l| l.1.lanes);
        let across = f.card().1;
        let mut push = |rect: Rect, hit: Hit, key: Option<Key>, t0: i64, t1: i64| {
            let shown = match (k, key) {
                (Some(k), Some(key)) => tl.regroup.origin(key, t0).map_or(rect, |o| lerp(o, rect, k)),
                _ => rect,
            };
            painted.push(Painted { rect, shown, hit, key, t0, t1 });
        };
        for i in tl.layout.visible(x0, x1) {
            let b = tl.layout.blocks[i];
            match b.kind {
                BlockKind::Column { shown } => {
                    for lane in 0..shown {
                        let pos = (b.first + lane) as usize;
                        let (a, c) = tl.item_extent(b.x0, b.x1, lane);
                        let t = tl.groups.times[pos];
                        push(f.rect(a, c, off, len), Hit::Item(pos), Some(Key::Item(tl.by_time[pos])), t, t);
                    }
                    if b.hidden() > 0 {
                        let (a, _) = tl.item_extent(b.x0, b.x1, 0);
                        let c0 = shown as f32 * (across + tm::SPACING);
                        let rect = f.rect(a, (c0, c0 + tm::BADGE_HEIGHT + 4.0), off, len);
                        let key = Key::More(tl.by_time[b.first as usize]);
                        push(rect, Hit::More(i), Some(key), b.t0, b.t1);
                    }
                }
                BlockKind::Cluster { level, group } => {
                    let start = tl.groups.level(level)[group as usize].start;
                    let (a, c) = tl.cluster_extent(b.x0, b.x1, lanes);
                    push(f.rect(a, c, off, len), Hit::Cluster(i), Some(Key::Cluster(level as u8, start)), b.t0, b.t1);
                }
                BlockKind::Gap { marker: true } => {
                    let rect = f.rect((b.x0, b.x1), (-tm::SPACING, f.across() - tm::SPACING), off, len);
                    push(rect, Hit::Gap(i), None, b.t0, b.t1);
                }
                _ => {}
            }
        }
        self.timeline.painted = painted;
    }

    /// The state a card is drawn in: of one item, or of the items `range` of a cluster.
    fn timeline_card_state(&self, hit: Hit, range: std::ops::Range<usize>) -> CardState {
        let tl = &self.timeline;
        let items = &tl.by_time[range];
        let selected = items.iter().filter(|&&i| self.sel.is_selected(i)).count();
        let single_row = match hit {
            Hit::Item(pos) => tl.order.get(pos).map(|&r| r as usize),
            _ => None,
        };
        CardState {
            selected: selected == items.len() && !items.is_empty(),
            partly: selected > 0 && selected < items.len(),
            hovered: tl.hovered == Some(hit) && tl.input.idle(),
            pressed: tl.input.pressed() == Some(hit),
            focused: self.keyboard_focus && self.sel.cursor.is_some_and(|c| items.contains(&c)),
            drop_target: single_row.is_some() && self.drop_row == single_row,
            inactive: self.inactive,
        }
    }

    fn paint_cards(&self, pt: &mut Painter, ic: &mut IconCtx, now: f64, buf: &mut String) {
        let tl = &self.timeline;
        let p = ic.palette;
        if let Some(k) = tl.regroup.progress(now) {
            for (from, to) in tl.regroup.vanished(&tl.painted) {
                let r = to.map_or(from, |to| lerp(from, to, k));
                card::ghost(pt, r, 1.0 - k, p);
            }
        }
        for c in &tl.painted {
            match c.hit {
                Hit::Item(pos) => {
                    let st = self.timeline_card_state(c.hit, pos..pos + 1);
                    card::item(self, pt, ic, c.shown, tl.by_time[pos], st, buf);
                }
                Hit::Cluster(i) => {
                    let b = tl.layout.blocks[i];
                    let BlockKind::Cluster { level, group } = b.kind else { continue };
                    let start = tl.groups.level(level)[group as usize].start;
                    let st = self.timeline_card_state(c.hit, b.positions());
                    card::cluster(self, pt, ic, c.shown, &b, (level, start), st, buf);
                }
                Hit::More(i) => {
                    let hidden = tl.layout.blocks[i].hidden();
                    card::more(pt, c.shown, hidden, tl.hovered == Some(c.hit), p, buf);
                }
                Hit::Gap(_) | Hit::Label(..) => {}
            }
        }
    }

    /// The gap markers across the band: a quiet zigzag through the middle of the cut stretch.
    fn paint_gaps(&self, pt: &mut Painter) {
        let tl = &self.timeline;
        let p = self.palette;
        let band = tl.frame.band;
        for c in tl.painted.iter().filter(|c| matches!(c.hit, Hit::Gap(_))) {
            let hovered = tl.hovered == Some(c.hit);
            let color = if hovered { p.accent } else { faded(p.text_tertiary, 0.7) };
            let r = c.rect.intersect(band);
            let mut points = [V2::ZERO; 24];
            let n = points.len();
            for (k, pnt) in points.iter_mut().enumerate() {
                let u = k as f32 / (n - 1) as f32;
                let zig = if k % 2 == 0 { -3.0 } else { 3.0 };
                *pnt = if tl.frame.vertical {
                    v2(r.left() + u * r.width(), r.center().y + zig)
                } else {
                    v2(r.center().x + zig, r.top() + u * r.height())
                };
            }
            pt.polyline(&points, 1.0, color);
        }
    }

    /// The band being dragged for a selection.
    fn paint_selection_band(&self, pt: &mut Painter) {
        let Some(r) = self.timeline_band_rect() else { return };
        let p = self.palette;
        pt.rect(r, 2.0, faded(p.accent, 0.12));
        pt.stroke(r, 2.0, 1.0, p.accent);
    }

    /// The date shown, quietly in the axis' corner: which time the items stand at.
    fn paint_header(&self, pt: &mut Painter) {
        let tl = &self.timeline;
        if tl.groups.is_empty() {
            return;
        }
        let p = self.palette;
        let label = t(tl.date.label());
        let small = pt.line_height(Size::Small);
        let (pos, align) = if tl.frame.vertical {
            (v2(tl.frame.axis.left() + tm::LABEL_PAD * 2.0, tl.frame.area.bottom() - small), Align::Left)
        } else {
            (v2(tl.frame.area.right() - tm::LABEL_PAD * 3.0, tl.frame.axis.top() + small / 2.0 + 2.0), Align::Right)
        };
        pt.text(pos, align, label, Size::Small, p.text_tertiary);
    }
}

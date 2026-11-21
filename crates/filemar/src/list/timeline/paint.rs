//! One frame of the timeline: the cards and stacks in view, the time axis below them (ticks and labels of the unit,
//! the coarser unit above as a context row whose first label stays at the left edge), the range being dragged, the
//! fanned out stack, the unit switch at the top left and the scroll bar. Only what is in view is touched.

use super::super::FileList;
use super::super::geom::{Rect, V2, v2};
use super::super::paint::IconCtx;
use super::super::text::{Align, Painter, Size, faded};
use super::Hit;
use super::card::{self, CardState};
use crate::icons::Icons;
use crate::shared::Shared;
use crate::theme::mix;
use crate::theme::timeline as tm;
use filemar_core::i18n::t;
use filemar_core::timeline::calendar;
use gpui::{BorrowAppContext as _, Bounds, Context, Hitbox, Pixels, Window};

/// Boundaries of one unit looked at per frame at most (the scale limits keep it far below).
const MAX_TICKS: usize = 4000;

impl FileList {
    pub(in crate::list) fn paint_timeline(
        &mut self,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let area = Rect::from_bounds(bounds);
        (self.timeline.area, self.body, self.origin) = (area, area, area.min);
        let top = area.top() + 2.0 * tm::SWITCH_MARGIN + tm::SWITCH_HEIGHT;
        let bottom = (area.bottom() - tm::AXIS_HEIGHT - super::super::scroll::BAR).max(top + 1.0);
        self.timeline.band = Rect::from_min_max(v2(area.left(), top), v2(area.right(), bottom));
        if let Some(to) = self.scroll.reset_to.take() {
            self.scroll.offset = to;
        }
        let mut moving = self.timeline_sync(cx);
        let content = v2(self.timeline.lane.width() + 2.0 * tm::LANE_PAD, area.height());
        self.scroll.update(content, area.size());
        let pointer = V2::from_point(window.mouse_position());
        self.pointer.pos = pointer;
        moving |= self.timeline_drag_scroll();
        self.timeline_hover(hitbox.is_hovered(window), pointer, cx);
        let now = crate::anim::now();
        let fan_duration = crate::anim::duration(tm::FAN_DURATION, &Shared::get(cx).settings);
        moving |= self.timeline.fan.open.is_moving(now, fan_duration);
        let fan_open = self.timeline.fan.open.get(now, fan_duration);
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
                self.paint_axis(pt, &mut buf);
                self.paint_entries(pt, &mut ic, &mut buf);
                self.paint_range(pt);
                self.paint_fan(pt, &mut ic, fan_open, &mut buf);
                self.paint_switch(pt, pointer);
                self.empty_message(pt, self.timeline.band);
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

    /// The state a card of `entry` is drawn in.
    fn timeline_card_state(&self, e: usize) -> CardState {
        let tl = &self.timeline;
        let entry = tl.lane.entries[e];
        let items = &tl.by_time[entry.positions()];
        let selected = items.iter().filter(|&&i| self.sel.is_selected(i)).count();
        let single_row = (!entry.is_stack()).then(|| tl.lane.order[entry.first as usize] as usize);
        CardState {
            selected: selected == items.len(),
            partly: selected > 0 && selected < items.len(),
            hovered: tl.hovered == Some(Hit::Entry(e)) && tl.input.range.is_none(),
            pressed: tl.input.pressed_entry() == Some(e),
            focused: self.keyboard_focus && self.sel.cursor.is_some_and(|c| items.contains(&c)),
            drop_target: single_row.is_some() && self.drop_row == single_row,
            inactive: self.inactive,
        }
    }

    fn paint_entries(&self, pt: &mut Painter, ic: &mut IconCtx, buf: &mut String) {
        let tl = &self.timeline;
        let offset = self.scroll.offset.x;
        let w = tl.card_size().1;
        let range = tl.lane.visible(tl.lane_x(tl.area.left() - w, offset), tl.lane_x(tl.area.right(), offset));
        let p = ic.palette;
        // Each card's time on the axis: a dot, a stack's span a line.
        let axis_y = tl.band.bottom() + 4.0;
        for e in range.clone() {
            let entry = tl.lane.entries[e];
            let st = self.timeline_card_state(e);
            let color = if st.selected || st.partly { p.accent } else { p.text_tertiary };
            let x0 = tl.screen_x(entry.x, offset);
            let last = tl.lane.times[entry.positions().end - 1];
            let x1 = tl.screen_x(tl.lane.x_of(last, tl.per_second), offset);
            if x1 - x0 > 2.0 {
                pt.rect(Rect::from_min_max(v2(x0, axis_y - 1.5), v2(x1, axis_y + 1.5)), 1.5, color);
            } else {
                pt.circle_filled(v2(x0, axis_y), 2.5, color);
            }
        }
        for e in range {
            let entry = tl.lane.entries[e];
            let rect = tl.card_rect(e, offset);
            let st = self.timeline_card_state(e);
            if entry.is_stack() {
                card::stack(self, pt, ic, rect, &entry, st, buf);
            } else {
                card::item(self, pt, ic, rect, tl.by_time[entry.first as usize], st, buf);
            }
        }
    }

    /// The time axis: a line, a tick per unit (where there is room) and the labels of the unit, the coarser unit's
    /// labels in a row below.
    fn paint_axis(&mut self, pt: &mut Painter, buf: &mut String) {
        let offset = self.scroll.offset.x;
        let p = self.palette;
        let mut labels = std::mem::take(&mut self.timeline.labels);
        labels.clear();
        let tl = &self.timeline;
        if tl.lane.is_empty() {
            self.timeline.labels = labels;
            return;
        }
        let area = tl.area;
        let line_y = tl.band.bottom() + 4.0;
        pt.rect(Rect::from_min_max(v2(area.left(), line_y - 0.5), v2(area.right(), line_y + 0.5)), 0.0, p.divider);
        let format = filemar_core::datetime::current();
        let (body, small) = (pt.line_height(Size::Body), pt.line_height(Size::Small));
        let minor_y = line_y + tm::TICK + 2.0 + small / 2.0;
        let major_y = minor_y + small / 2.0 + 2.0 + body / 2.0;
        let t0 = tl.lane.time_at(tl.lane_x(area.left(), offset), tl.per_second);
        let t1 = tl.lane.time_at(tl.lane_x(area.right(), offset), tl.per_second);
        let unit = tl.unit;
        let spacing = (unit.seconds() * tl.per_second) as f32;
        let mut b = calendar::floor(t0, unit);
        let mut right = f32::MIN;
        for _ in 0..MAX_TICKS {
            if b > t1 {
                break;
            }
            let next = calendar::next(b, unit);
            let x = tl.screen_x(tl.lane.x_of(b, tl.per_second), offset);
            let x_next = tl.screen_x(tl.lane.x_of(next, tl.per_second), offset);
            if spacing >= tm::TICK_MIN_SPACING {
                pt.rect(Rect::from_min_size(v2(x - 0.5, line_y), v2(1.0, tm::TICK)), 0.0, p.divider);
            }
            calendar::label(b, unit, false, &format, buf);
            let line = pt.shape(buf, Size::Small, p.text_secondary);
            let w = f32::from(line.width());
            let lx = x + 3.0;
            if lx >= right + tm::LABEL_GAP {
                let hot = Rect::from_min_max(v2(x, line_y), v2(x_next.max(lx + w + 3.0), minor_y + small / 2.0));
                let color =
                    if self.timeline.hovered == Some(Hit::Label(b, next)) { p.accent } else { p.text_secondary };
                let line = if color == p.text_secondary { line } else { pt.shape(buf, Size::Small, color) };
                pt.line(&line, lx, minor_y, Size::Small);
                labels.push((hot, b, next));
                right = lx + w;
            }
            b = next;
        }
        if let Some(coarse) = unit.coarser() {
            let mut b = calendar::floor(t0, coarse);
            for _ in 0..MAX_TICKS {
                if b > t1 {
                    break;
                }
                let next = calendar::next(b, coarse);
                let x = tl.screen_x(tl.lane.x_of(b, tl.per_second), offset);
                let x_next = tl.screen_x(tl.lane.x_of(next, tl.per_second), offset);
                calendar::label(b, coarse, true, &format, buf);
                let hovered = self.timeline.hovered == Some(Hit::Label(b, next));
                let line = pt.shape(buf, Size::Body, if hovered { p.accent } else { p.text });
                let w = f32::from(line.width());
                // The label of the unit at the left edge stays there until the next one pushes it away.
                let lx = (x + 3.0).max(area.left() + 6.0).min(x_next - w - tm::LABEL_GAP);
                if lx + w > area.left() && lx < area.right() {
                    pt.line(&line, lx, major_y, Size::Body);
                    let hot =
                        Rect::from_min_max(v2(lx - 3.0, major_y - body / 2.0), v2(lx + w + 3.0, major_y + body / 2.0));
                    labels.push((hot, b, next));
                }
                if x > area.left() {
                    pt.rect(Rect::from_min_size(v2(x - 0.5, line_y), v2(1.0, tm::TICK * 2.0)), 0.0, p.text_tertiary);
                }
                b = next;
            }
        }
        self.timeline.labels = labels;
    }

    /// The range being dragged across the lane.
    fn paint_range(&self, pt: &mut Painter) {
        let tl = &self.timeline;
        let Some((a, b)) = tl.input.range else { return };
        let offset = self.scroll.offset.x;
        let (x0, x1) = (tl.screen_x(a.min(b), offset), tl.screen_x(a.max(b), offset));
        let r = Rect::from_min_max(v2(x0, tl.band.top()), v2(x1, tl.band.bottom() + 8.0));
        let p = self.palette;
        pt.rect(r, 0.0, faded(p.accent, 0.12));
        pt.rect(Rect::from_min_size(v2(x0, r.top()), v2(1.0, r.height())), 0.0, p.accent);
        pt.rect(Rect::from_min_size(v2(x1 - 1.0, r.top()), v2(1.0, r.height())), 0.0, p.accent);
    }

    /// The hovered stack fanned out over its top: its first cards side by side on a flat arc, growing out of it.
    fn paint_fan(&mut self, pt: &mut Painter, ic: &mut IconCtx, open: f32, buf: &mut String) {
        let mut cards = std::mem::take(&mut self.timeline.fan.cards);
        cards.clear();
        let offset = self.scroll.offset.x;
        let tl = &self.timeline;
        let Some(e) = tl.fan.entry.filter(|&e| e < tl.lane.entries.len()) else {
            self.timeline.fan.cards = cards;
            return;
        };
        let entry = tl.lane.entries[e];
        let stack = tl.card_rect(e, offset);
        let n = (entry.count as usize).min(tm::FAN_MAX);
        let (fw, fh) = (stack.width() * tm::FAN_SCALE, stack.height() * tm::FAN_SCALE);
        let step = fw * (1.0 - tm::FAN_OVERLAP);
        let total = step * (n - 1) as f32 + fw;
        let left = (stack.center().x - total / 2.0)
            .clamp(tl.area.left() + 8.0, (tl.area.right() - 8.0 - total).max(tl.area.left() + 8.0));
        let base = (stack.top() - fh * 0.55).max(tl.area.top() + 4.0);
        let mut region = stack;
        for k in 0..n {
            let u = if n > 1 { k as f32 / (n - 1) as f32 } else { 0.5 };
            let target = Rect::from_min_size(
                v2(left + k as f32 * step, base + tm::FAN_ARC * (2.0 * u - 1.0).powi(2)),
                v2(fw, fh),
            );
            let from = Rect::from_center_size(stack.center(), v2(fw, fh));
            let r = Rect::from_min_max(
                from.min + (target.min - from.min) * open,
                from.max + (target.max - from.max) * open,
            );
            region = Rect::from_min_max(
                v2(region.left().min(r.left()), region.top().min(r.top())),
                v2(region.right().max(r.right()), region.bottom().max(r.bottom())),
            );
            cards.push((r, entry.first as usize + k));
        }
        let p = ic.palette;
        for &(r, pos) in &cards {
            let item = tl.by_time[pos];
            let st = CardState {
                selected: self.sel.is_selected(item),
                hovered: tl.hovered == Some(Hit::Fanned(pos)),
                pressed: tl.input.pressed_fanned() == Some(pos),
                focused: self.keyboard_focus && self.sel.cursor == Some(item),
                inactive: self.inactive,
                ..CardState::default()
            };
            pt.rect(r.translate(v2(0.0, 3.0)), tm::CARD_RADIUS, faded(gpui::black().into(), 0.18));
            card::item(self, pt, ic, r, item, st, buf);
        }
        // More items than cards: the last card says how many more there are (a click zooms into the stack).
        let more = entry.count as usize - n;
        if more > 0
            && let Some(&(r, _)) = cards.last()
        {
            pt.rect(r, tm::CARD_RADIUS, faded(p.content, 0.82));
            buf.clear();
            buf.push_str(&filemar_core::tf!("timeline.more", more));
            pt.text(r.center(), Align::Center, buf, Size::Body, p.text);
        }
        self.timeline.fan.region = Rect::from_min_max(region.min - v2(6.0, 6.0), region.max + v2(6.0, 6.0));
        self.timeline.fan.cards = cards;
    }

    /// The unit switch at the top left: one segment per fitting unit, the shown one highlighted.
    fn paint_switch(&mut self, pt: &mut Painter, pointer: V2) {
        let mut segments = std::mem::take(&mut self.timeline.switch);
        segments.clear();
        let tl = &self.timeline;
        if tl.lane.is_empty() {
            self.timeline.switch = segments;
            return;
        }
        let p = self.palette;
        let origin = tl.area.min + v2(tm::SWITCH_MARGIN, tm::SWITCH_MARGIN);
        let mut x = origin.x;
        for &unit in &tl.fitting {
            let line = pt.shape(t(unit.label()), Size::Body, p.text);
            let w = f32::from(line.width()) + 2.0 * tm::SWITCH_PAD;
            segments.push((Rect::from_min_size(v2(x, origin.y), v2(w, tm::SWITCH_HEIGHT)), unit));
            x += w;
        }
        let whole = Rect::from_min_max(origin, v2(x, origin.y + tm::SWITCH_HEIGHT));
        let radius = crate::theme::metrics::RADIUS_CONTROL as f32;
        pt.rect(whole, radius, mix(p.content, p.text, if p.dark { 0.08 } else { 0.04 }));
        pt.stroke(whole, radius, 1.0, mix(p.content, p.text, 0.14));
        for &(r, unit) in &segments {
            let shown = unit == tl.unit;
            let inner = r.shrink2(v2(2.0, 2.0));
            if shown {
                pt.rect(inner, radius, mix(p.content, p.accent, 0.22));
            } else if r.contains(pointer) {
                pt.rect(inner, radius, mix(p.content, p.text, 0.08));
            }
            let color = if shown { p.text } else { p.text_secondary };
            pt.text(r.center(), Align::Center, t(unit.label()), Size::Body, color);
        }
        self.timeline.switch = segments;
    }
}

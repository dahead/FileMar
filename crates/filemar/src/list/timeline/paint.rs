//! One frame of the timeline: the sky, the towers in view with their segments (each item in its class's tint, the
//! selected ones in the accent, a folder or tower cut short marked by two slanted lines), their reflection in the
//! water, the axis with its labels, the range being dragged, the transitions, the unit switch and the scroll bar.
//! Only what is in view is touched: the towers come from binary searches, a tower whose segments are too thin to
//! tell apart is drawn as its runs of one class.

use super::super::FileList;
use super::super::geom::{Rect, V2, v2};
use super::super::text::{Painter, faded};
use super::{Frame, Hit, fx};
use crate::shared::Shared;
use crate::theme::mix;
use crate::theme::timeline::{self as tm, SkyColors};
use gpui::{Bounds, Context, Hitbox, Pixels, Rgba, Window};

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
        let vertical = Shared::get(cx).settings.timeline_vertical;
        let bar = super::super::scroll::BAR;
        let frame = if vertical {
            let axis = area.left() + area.width() * (1.0 - tm::SKY_SHARE_VERTICAL);
            let sky = (area.right() - bar - tm::SWITCH_MARGIN - axis).max(1.0);
            Frame { area, vertical, axis, zero: 0.0, sky, sea: axis - area.left(), unit: 1.0 }
        } else {
            let axis = area.top() + area.height() * tm::SKY_SHARE;
            let sky = (axis - area.top() - tm::TOP_PAD).max(1.0);
            Frame { area, vertical, axis, zero: 0.0, sky, sea: area.bottom() - axis, unit: 1.0 }
        };
        let mut moving = self.timeline_sync(frame, cx);
        let pointer = V2::from_point(window.mouse_position());
        self.pointer.pos = pointer;
        moving |= self.timeline_drag_scroll();
        self.timeline_hover(hitbox.is_hovered(window), pointer, cx);
        let now = crate::anim::now();
        let glow = crate::anim::duration(tm::GLOW, &Shared::get(cx).settings);
        moving |= self.timeline.fx.moving(now, glow);
        let old_tip = self.pointer.tip.map(|t| t.1);
        self.pointer.tip = self.timeline_tip();
        let colors = SkyColors::new(self.palette);
        let offset = self.timeline_offset();
        let f = self.timeline.frame;
        let mut buf = std::mem::take(&mut self.buf);
        let mut pt = Painter::new(window, cx);
        pt.clipped(area, |pt| {
            fx::paint_sky(pt, &f, &colors, offset);
            fx::paint_streaks(pt, &f, &colors, &self.timeline.fx, now);
            self.paint_reflection(pt, &colors, now);
            fx::paint_water(pt, &f, &colors);
            fx::paint_horizon(pt, &f, &colors);
            self.paint_towers(pt, &colors, now, glow);
            self.paint_axis(pt, &colors, &mut buf);
            self.paint_range(pt, &colors);
            fx::paint_flash(pt, &f, &colors, &self.timeline.fx, now);
            self.paint_switch(pt, pointer);
            self.empty_message(pt, area);
            self.scroll.paint(pt, area, pointer, self.palette);
        });
        self.buf = buf;
        if self.pointer.tip.map(|t| t.1) != old_tip {
            cx.notify(); // the tooltip target moved (render places it)
        }
        if moving {
            crate::anim::request_frame(window, cx);
        }
        super::input::listen(cx.entity().downgrade(), hitbox, window);
    }

    /// The hovered segment for its tooltip (a thin one gets a slightly larger target).
    fn timeline_tip(&self) -> Option<(Rect, u32)> {
        let tl = &self.timeline;
        let Some(Hit::Segment(pos)) = tl.hovered else { return None };
        if tl.input.range.is_some() {
            return None;
        }
        let r = tl.segment_rect(pos)?;
        let grow = v2(((8.0 - r.width()) / 2.0).max(0.0), ((8.0 - r.height()) / 2.0).max(0.0));
        Some((Rect::from_min_max(r.min - grow, r.max + grow), tl.by_pos[pos]))
    }

    /// Pixels per unit of tower `i` at height `h` (a tower raised to the least height spreads its segments).
    fn timeline_scale(&self, i: usize, h: f32, grow: f32) -> f32 {
        let tl = &self.timeline;
        let units = tl.sky.towers[i].units;
        if units * tl.frame.unit < tm::TOWER_MIN { h / units.max(1e-3) } else { tl.frame.unit * grow }
    }

    fn paint_towers(&self, pt: &mut Painter, c: &SkyColors, now: f64, glow_duration: f32) {
        let tl = &self.timeline;
        let f = tl.frame;
        let (u0, u1) = f.lane_range();
        let w = tl.bar();
        let detailed = f.unit >= tm::SEGMENT_MIN;
        let any_selected = self.has_selection();
        let selected = if self.inactive { mix(c.selected, c.label, 0.5) } else { c.selected };
        for i in tl.sky.visible(u0 - w, u1) {
            let tower = tl.sky.towers[i];
            let grow = tl.fx.grow(f.zero + tower.u + w / 2.0, &f, now);
            let (h, cut) = tl.tower_height(i, grow);
            if h < 0.5 {
                continue;
            }
            let s = self.timeline_scale(i, h, grow);
            let glow = if tl.fx.glow_tower == Some(i) { tl.fx.glow.get(now, glow_duration) } else { 0.0 };
            let lit = |col: Rgba| if glow > 0.0 { mix(col, c.flash, 0.28 * glow) } else { col };
            if glow > 0.0 {
                pt.rect(f.rect(tower.u - 3.0, tower.u + w + 3.0, 0.0, h + 3.0), 3.0, faded(c.selected, 0.13 * glow));
            }
            let (a, b) = (tower.u, tower.u + w);
            if detailed {
                for pos in tower.positions() {
                    let v0 = tl.sky.base[pos] * s;
                    if v0 >= h {
                        break;
                    }
                    let v1 = ((tl.sky.base[pos] + tl.sky.weight[pos]) * s).min(h);
                    let gap = if v1 - v0 >= tm::SEGMENT_MIN && v1 < h { 1.0 } else { 0.0 };
                    let item = tl.by_pos[pos];
                    let color = if self.sel.is_selected(item) { selected } else { c.segment(tl.sky.classes[pos]) };
                    pt.rect(f.rect(a, b, v0, v1 - gap), 0.0, lit(color));
                }
            } else {
                for run in &tl.sky.runs[tower.run_range()] {
                    let v0 = run.base * s;
                    if v0 >= h {
                        break;
                    }
                    let v1 = ((run.base + run.units) * s).min(h);
                    pt.rect(f.rect(a, b, v0, v1), 0.0, lit(c.segment(run.class)));
                }
                if any_selected {
                    for pos in tower.positions() {
                        if self.sel.is_selected(tl.by_pos[pos]) {
                            let v0 = tl.sky.base[pos] * s;
                            let v1 = (v0 + (tl.sky.weight[pos] * s).max(1.5)).min(h);
                            if v0 < h {
                                pt.rect(f.rect(a, b, v0, v1), 0.0, lit(selected));
                            }
                        }
                    }
                }
            }
            // A glint on top, like light catching a roof.
            pt.rect(f.rect(a, b, (h - 1.0).max(0.0), h), 0.0, faded(c.flash, 0.35 + 0.4 * glow));
            // Folders with more entries than their height shows, and a tower cut at the reference height.
            for pos in tower.positions().take_while(|&p| tl.sky.classes[p] == tm::FOLDER_RANK) {
                let (v0, v1) = (tl.sky.base[pos] * s, ((tl.sky.base[pos] + tl.sky.weight[pos]) * s).min(h));
                if tl.sky.capped[pos] && v1 - v0 >= 8.0 {
                    break_mark(pt, &f, a, b, (v0 + v1) / 2.0, c.sky_horizon);
                }
            }
            if cut && h >= 16.0 {
                break_mark(pt, &f, a, b, h - 8.0, c.sky_horizon);
            }
            self.paint_marks(pt, &f, i, s, h, c);
        }
    }

    /// The keyboard's item and a folder a drag would drop into: a ring around their segment.
    fn paint_marks(&self, pt: &mut Painter, f: &Frame, i: usize, s: f32, h: f32, c: &SkyColors) {
        let tl = &self.timeline;
        let tower = tl.sky.towers[i];
        let ring = |pt: &mut Painter, pos: usize, color: Rgba| {
            let v0 = tl.sky.base[pos] * s;
            let v1 = ((tl.sky.base[pos] + tl.sky.weight[pos]) * s).min(h).max(v0 + 2.0);
            let r = f.rect(tower.u, tower.u + tl.bar(), v0, v1);
            pt.stroke(Rect::from_min_max(r.min - v2(2.0, 2.0), r.max + v2(2.0, 2.0)), 2.0, 1.5, color);
        };
        if self.keyboard_focus
            && let Some(pos) = self.sel.cursor.and_then(|c| self.timeline_pos_of(c))
            && tower.positions().contains(&pos)
        {
            ring(pt, pos, c.accent);
        }
        if let Some(row) = self.drop_row
            && let Some(&pos) = tl.sky.position.get(row)
            && tower.positions().contains(&(pos as usize))
        {
            ring(pt, pos as usize, c.selected);
        }
    }

    /// The towers mirrored in the water: their runs, faint; the hovered tower's reflection ripples for a moment.
    fn paint_reflection(&self, pt: &mut Painter, c: &SkyColors, now: f64) {
        let tl = &self.timeline;
        let f = tl.frame;
        let (u0, u1) = f.lane_range();
        let w = tl.bar();
        let ripple = tl.fx.ripple(now);
        for i in tl.sky.visible(u0 - w - tm::RIPPLE_AMPLITUDE, u1) {
            let tower = tl.sky.towers[i];
            let grow = tl.fx.grow(f.zero + tower.u + w / 2.0, &f, now);
            let (h, _) = tl.tower_height(i, grow);
            let s = self.timeline_scale(i, h, grow) * tm::REFLECTION;
            let depth = (h * tm::REFLECTION).min(f.sea);
            let runs = &tl.sky.runs[tower.run_range()];
            match ripple.filter(|_| tl.fx.glow_tower == Some(i)) {
                Some(k) => {
                    // Slices that sway sideways, calming down.
                    let mut d = 0.0;
                    while d < depth {
                        let units = d / s.max(1e-3);
                        let Some(run) = runs.iter().rev().find(|r| r.base <= units) else { break };
                        let du = (k * 14.0 + d * 0.35).sin() * tm::RIPPLE_AMPLITUDE * (1.0 - k);
                        let r = f.rect(tower.u + du, tower.u + w + du, -(d + 2.0).min(depth), -d);
                        pt.rect(r, 0.0, faded(c.segment(run.class), 0.34));
                        d += 3.0;
                    }
                }
                None => {
                    for run in runs {
                        let v0 = run.base * s;
                        if v0 >= depth {
                            break;
                        }
                        let v1 = ((run.base + run.units) * s).min(depth);
                        pt.rect(f.rect(tower.u, tower.u + w, -v1, -v0), 0.0, faded(c.segment(run.class), 0.3));
                    }
                }
            }
        }
    }
}

/// Two slanted lines across a bar at height `v`: more is there than the bar shows.
fn break_mark(pt: &mut Painter, f: &Frame, a: f32, b: f32, v: f32, color: Rgba) {
    for dv in [-2.0, 2.0] {
        let points = [f.point(a - 1.0, v + dv - 2.0), f.point(b + 1.0, v + dv + 2.0)];
        pt.polyline(&points, 1.5, color);
    }
}

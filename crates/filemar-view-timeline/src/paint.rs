//! One frame of the timeline: the sky by age with its stars, the coarser unit's silhouettes, the towers in view with
//! their segments (each item in its class's tint, a folder shaped like one in its folder color, the selected ones in
//! the accent, the hovered one lit and outlined, a column cut at the reference height fading out at its top with a
//! mark above it where the fade hides a selected item, in wide towers the segments' content, the lit windows of recent
//! files), the watcher's changes, the ground with its weekend and night strips, the axis, its labels and the hovered
//! range's plaque, the range being dragged, the transitions and the scroll bar. Only what is in view is touched: the
//! towers come from binary searches, a column whose segments are too thin to tell apart is drawn as its runs of one
//! class.

use super::Timeline;
use super::frame::Reach;
use super::scenery::WindowAt;
use super::spot::Light;
use super::{Frame, Hit, Stand, fx, scenery};
use crate::model::StackClass;
use crate::model::{ColumnIx, SkyPos};
use crate::theme::{self as tm, SkyColors};
use filemar_fs::listing::ItemIx;
use filemar_ui_base::axis::Orientation;
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Painter, faded};
use filemar_ui_base::theme::mix;
use filemar_view::paint::IconCtx;
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_host::with_icons;
use gpui::App;
use gpui::{Bounds, Hitbox, Pixels, Rgba, Window};

impl Timeline {
    pub(crate) fn paint_frame(
        &mut self,
        vcx: &mut ViewMut<'_>,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let area = Rect::from_bounds(bounds);
        vcx.core.viewport_mut().set_body(area);
        vcx.core.viewport_mut().set_origin(area.min);
        if let Some(to) = vcx.core.viewport_mut().scroll_mut().reset_to.take() {
            vcx.core.viewport_mut().scroll_mut().offset = to;
        }
        let bar = filemar_view::scroll::breadth(vcx.core.palette());
        // The labels keep their room; a view too small for it gives up some of it rather than all of the sky.
        let orientation = self.prefs.own.orientation;
        let (axis, sky) = match orientation {
            Orientation::Vertical => {
                let axis = area.left() + tm::LABEL_ROOM_VERTICAL.min(area.width() * 0.5);
                (axis, (area.right() - bar - tm::MARGIN - axis).max(1.0))
            }
            Orientation::Horizontal => {
                let axis = area.bottom() - (tm::LABEL_ROOM + bar).min(area.height() * 0.5);
                (axis, (axis - area.top() - tm::TOP_PAD).max(1.0))
            }
        };
        let frame = Frame { area, orientation, axis, zero: 0.0, sky, unit: 1.0 };
        let mut moving = self.sync(vcx, frame);
        let pointer = V2::from_point(window.mouse_position());
        vcx.core.pointer_mut().pos = pointer;
        moving |= self.drag_scroll(vcx);
        self.hover(hitbox.is_hovered(window), pointer, self.prefs.motion);
        moving |= self.spot(vcx, window.modifiers().alt);
        let now = filemar_ui_base::anim::now();
        let glow = self.prefs.motion.duration(tm::GLOW);
        let light = self.light(&vcx.read(), now, self.prefs.motion.duration(tm::SPOT_FADE));
        moving |= self.scenery.fx.moving(now, glow);
        moving |= self.scenery.live.moving(now);
        let old_tip = vcx.core.pointer().tip.map(|t| t.1);
        vcx.core.pointer_mut().tip =
            self.tip(&vcx.read()).map(|(rect, item)| (rect, vcx.core.content().item_ref(item)));
        let colors = SkyColors::new(vcx.core.palette());
        let offset = self.offset(&vcx.read());
        let f = self.frame;
        let mut buf = std::mem::take(&mut self.axis.buf);
        let (scale, thumbnails) = (window.scale_factor(), self.prefs.thumbnails.shown());
        with_icons(vcx.host(), cx, |icons, cx| {
            vcx.core.icon_generation(icons);
            icons.drop_evicted(window, cx);
            let mut pt = Painter::new(window, cx);
            let mut ic = IconCtx::new(icons, scale, thumbnails, vcx.core, &pt);
            pt.clipped(area, |pt| {
                fx::paint_sky(pt, &f, &colors);
                self.paint_age(pt, &colors);
                self.paint_stars(pt, &colors, offset);
                self.paint_backdrop(pt, &colors, now);
                fx::paint_streaks(pt, &f, &colors, &self.scenery.fx, now);
                self.paint_ground_rest(pt, &colors);
                fx::paint_horizon(pt, &f, &colors);
                self.paint_towers(&vcx.read(), pt, &mut ic, &colors, (now, glow), light);
                self.paint_live(&vcx.read(), pt, &colors, now);
                self.paint_axis(pt, &colors, &mut buf);
                self.paint_plaque(vcx, pt, &colors);
                self.paint_range(pt, &colors);
                fx::paint_flash(pt, &f, &colors, &self.scenery.fx, now);
                vcx.empty_message(pt, area);
                let palette = vcx.core.palette();
                vcx.core.viewport_mut().scroll_mut().paint(
                    pt,
                    area,
                    pointer,
                    filemar_view::scroll::IdleBar::Hidden,
                    palette,
                );
            });
            filemar_view::paint::icons_painted(vcx.core, &mut pt, &mut ic);
        });
        self.axis.buf = buf;
        if vcx.core.pointer().tip.map(|t| t.1) != old_tip {
            vcx.notify(); // the tooltip target moved (render places it)
        }
        if moving {
            filemar_ui_base::anim::request_frame(window, cx);
        }
    }

    fn paint_towers(
        &self,
        vcx: &ViewRead<'_>,
        pt: &mut Painter,
        ic: &mut IconCtx,
        c: &SkyColors,
        (now, glow_duration): (f64, f32),
        light: Light,
    ) {
        let f = self.frame;
        let Reach { lo: u0, hi: u1 } = f.lane_range();
        let Some(order) = self.order(vcx) else { return };
        let w = self.sky.bar();
        let content = self.detailed();
        let any_selected = vcx.core.has_selection();
        let selected = if vcx.core.viewport().inactive() { mix(c.selected, c.label, 0.5) } else { c.selected };
        let spot = light.0 > 0.0;
        let window = |lit: bool, sky: Rgba| light.tint(c.window, lit, c, sky);
        for k in self.sky.visible(u0 - w, u1).flat_map(|i| self.sky[i].columns()) {
            let column = self.sky[k];
            let i = column.tower;
            let tower = self.sky[i];
            let Reach { lo: a, hi: b } = self.lane_of(k);
            let grow = self.scenery.fx.grow(f.zero + tower.u + w / 2.0, &f, now);
            let st = self.stand(k, grow);
            let (h, cut, s) = (st.h, st.cut, st.scale);
            if h < 0.5 || b < u0 || a > u1 {
                continue;
            }
            let glow =
                if self.scenery.fx.glow_tower == Some(i) { self.scenery.fx.glow.get(now, glow_duration) } else { 0.0 };
            let lit = |col: Rgba| if glow > 0.0 { mix(col, c.flash, 0.28 * glow) } else { col };
            if glow > 0.0 {
                // A frame of light around the tower: each of its columns lights its own part.
                let columns = tower.columns();
                let (first, last) = (k == columns.start(), Some(k) == columns.last());
                let from = if first { a - tm::GLOW_FRAME } else { a };
                let to = if last { b + tm::GLOW_FRAME } else { b + tm::SEGMENT_GAP };
                let radius = if first && last { tm::GLOW_FRAME } else { 0.0 };
                pt.rect(f.rect(from, to, 0.0, h + tm::GLOW_FRAME), radius, faded(c.selected, 0.13 * glow));
            }
            // What the spotlight dims fades towards the sky behind the column.
            let sky = self.sky_color(c, (a + b) / 2.0, h / 2.0);
            let windows = self.tower_lit(i);
            // Segments tall enough to tell apart, the lightest ones too or, where they show their content, on average.
            let unit = f.unit * column.scale;
            let detailed = unit >= tm::SEGMENT_MIN || content && unit * column.segment() >= tm::DETAIL_ICON_SIZES[0];
            if detailed {
                for pos in column.positions() {
                    let v0 = self.sky.base(pos) * s;
                    if v0 >= h {
                        break;
                    }
                    let v1 = ((self.sky.base(pos) + self.sky.weight(pos)) * s).min(h);
                    let gap = if v1 - v0 >= tm::SEGMENT_MIN && v1 < h { tm::SEGMENT_GAP } else { 0.0 };
                    let item = order.by_pos[pos];
                    let class = self.sky.class(pos);
                    let color = match class {
                        _ if vcx.core.sel().is_selected(item) => selected,
                        StackClass::Folder => self.folder_color(vcx, item, c),
                        StackClass::File(_) => c.segment(class),
                    };
                    let color = light.tint(color, self.lit(pos), c, sky);
                    match class {
                        StackClass::Folder => {
                            paint_folder(pt, &f, Reach { lo: a, hi: b }, Reach { lo: v0, hi: v1 - gap }, lit(color))
                        }
                        StackClass::File(_) => pt.rect(f.rect(a, b, v0, v1 - gap), 0.0, lit(color)),
                    }
                    let shown = content && grow >= 1.0 && v1 <= st.hidden_from();
                    if shown {
                        let segment = super::detail::Segment { item, class, rect: f.rect(a, b, v0, v1 - gap) };
                        super::detail::paint_segment_detail(vcx, pt, ic, segment, lit(color));
                    }
                    if windows && self.window_at(pos) {
                        let color = lit(window(self.lit(pos), sky));
                        let at = if shown { WindowAt::Corner } else { WindowAt::Middle };
                        let up = Reach { lo: v0, hi: v1 - gap };
                        scenery::paint_window(pt, &f, Reach { lo: a, hi: b }, up, color, at, c.halo);
                    }
                }
            } else {
                for run in self.sky.runs_of(&column) {
                    let v0 = run.base * s;
                    if v0 >= h {
                        break;
                    }
                    let v1 = ((run.base + run.units) * s).min(h);
                    pt.rect(f.rect(a, b, v0, v1), 0.0, lit(light.tint(c.segment(run.class), false, c, sky)));
                }
                if windows {
                    // Too thin to tell apart: the lit windows over their runs, at least a line each.
                    for pos in column.positions().filter(|&pos| self.window_at(pos)) {
                        let v0 = self.sky.base(pos) * s;
                        let v1 = (v0 + (self.sky.weight(pos) * s).max(1.5)).min(h);
                        if v0 < h {
                            let color = lit(window(self.lit(pos), sky));
                            let up = Reach { lo: v0, hi: v1 };
                            scenery::paint_window(pt, &f, Reach { lo: a, hi: b }, up, color, WindowAt::Middle, false);
                        }
                    }
                }
                if spot {
                    // Too thin to tell apart: the lit ones over their dimmed runs, at least a line each.
                    for pos in column.positions().filter(|&pos| self.lit(pos)) {
                        let v0 = self.sky.base(pos) * s;
                        let v1 = (v0 + (self.sky.weight(pos) * s).max(1.5)).min(h);
                        if v0 < h {
                            pt.rect(
                                f.rect(a, b, v0, v1),
                                0.0,
                                lit(light.tint(c.segment(self.sky.class(pos)), true, c, sky)),
                            );
                        }
                    }
                }
                if any_selected {
                    for pos in column.positions() {
                        if vcx.core.sel().is_selected(order.by_pos[pos]) {
                            let v0 = self.sky.base(pos) * s;
                            let v1 = (v0 + (self.sky.weight(pos) * s).max(1.5)).min(h);
                            if v0 < h {
                                pt.rect(f.rect(a, b, v0, v1), 0.0, lit(selected));
                            }
                        }
                    }
                }
            }
            if cut {
                // Taller than the view fits: the column fades into the sky, as if it went on.
                let sky = self.sky_color(c, (a + b) / 2.0, h);
                pt.gradient(f.rect(a, b, h - st.fade(), h), f.sky_angle(), sky, faded(sky, 0.0));
                // A lit item the fade hides shows as a mark above the column, a selected one too.
                let mut hidden = self.hidden(k, st);
                if spot && hidden.any(|pos| self.lit(pos)) {
                    let Reach { lo: m0, hi: m1 } = st.mark();
                    pt.rect(f.rect(a, b, m0, m1), 1.0, faded(c.flash, light.0));
                }
                if any_selected && self.hidden(k, st).any(|pos| vcx.core.sel().is_selected(order.by_pos[pos])) {
                    let Reach { lo: m0, hi: m1 } = st.mark();
                    pt.rect(f.rect(a, b, m0, m1), 1.0, selected);
                }
            } else {
                // A glint on top, like light catching a roof.
                pt.rect(f.rect(a, b, (h - 1.0).max(0.0), h), 0.0, faded(c.flash, 0.35 + 0.4 * glow));
            }
            if glow > 0.0
                && let Some(Hit::Segment(pos)) = self.hover.hovered()
                && column.positions().contains(pos)
            {
                // The hovered segment (its tooltip's), lit and outlined; a thin one at least two pixels.
                let Reach { lo: v0, hi: v1 } = self.span(pos, st);
                let r = f.rect(a, b, v0, v1.max(v0 + 2.0));
                pt.rect(r, 0.0, faded(c.flash, tm::HOVER_LIGHT * glow));
                let line = v2(tm::HOVER_LINE, tm::HOVER_LINE);
                pt.stroke(Rect::from_min_max(r.min - line, r.max + line), 1.0, tm::HOVER_LINE, faded(c.axis, glow));
            }
            self.paint_marks(vcx, pt, &f, k, st, c);
        }
    }

    /// A folder's tint: the color the user gave it, else the folder yellow.
    pub(super) fn folder_color(&self, vcx: &ViewRead<'_>, item: ItemIx, c: &SkyColors) -> Rgba {
        match vcx.folder_color(item) {
            Some(rgb) => mix(rgb.to_rgba(), c.label_major, 0.12),
            None => c.segment(StackClass::Folder),
        }
    }

    /// The keyboard's item and a folder a drag would drop into, where column `i` holds them: a ring around their
    /// segment, or around the column's mark where the fade of a cut column hides it.
    fn paint_marks(&self, vcx: &ViewRead<'_>, pt: &mut Painter, f: &Frame, i: ColumnIx, st: Stand, c: &SkyColors) {
        let positions = self.sky[i].positions();
        let Reach { lo: a, hi: b } = self.lane_of(i);
        let ring = |pt: &mut Painter, pos: SkyPos, color: Rgba| {
            let Reach { lo: v0, hi: v1 } = self.span(pos, st);
            let r = f.rect(a, b, v0, v1.max(v0 + 2.0));
            pt.stroke(Rect::from_min_max(r.min - v2(2.0, 2.0), r.max + v2(2.0, 2.0)), 2.0, 1.5, color);
        };
        if vcx.core.viewport().keyboard_focus()
            && let Some(pos) = vcx.core.sel().cursor().and_then(|c| self.pos_of(vcx, c))
            && positions.contains(pos)
        {
            ring(pt, pos, c.accent);
        }
        if let Some(row) = vcx.core.viewport().drop_row()
            && let Some(pos) = self.sky.pos_of_row(row)
            && positions.contains(pos)
        {
            ring(pt, pos, c.selected);
        }
    }
}

/// A folder segment `up` its column spanning `along` the axis, shaped like a folder seen from the
/// side: its body, and its tab over the first part of its top with a notch beside it, so folders stand apart from
/// the files' plain blocks. A segment too small for the shape is a plain block.
fn paint_folder(pt: &mut Painter, f: &Frame, along: Reach, up: Reach, color: Rgba) {
    let (Reach { lo: a, hi: b }, Reach { lo: v0, hi: v1 }) = (along, up);
    let tab = ((v1 - v0) * tm::FOLDER_TAB_SHARE).min(tm::FOLDER_TAB);
    if tab < 1.0 || b - a < tm::FOLDER_MIN_WIDTH {
        pt.rect(f.rect(a, b, v0, v1), 0.0, color);
        return;
    }
    pt.rect(f.rect(a, b, v0, v1 - tab), 0.0, color);
    pt.rect(f.rect(a, a + (b - a) * tm::FOLDER_TAB_WIDTH, v1 - tab - 0.5, v1), 1.0, color);
}

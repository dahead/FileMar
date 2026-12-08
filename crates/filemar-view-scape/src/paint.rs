//! One frame of the landscape: sky (lit by the clock, with stars) and ground, then in GPUI layers the ground grid,
//! links and lit trail ([`super::ground`]) and the platforms with the contact shadows of their near blocks, then the
//! files back to front – near ones as one path of triangles per side (no tessellation), small far ones as two
//! rectangles, each aged by its patina, the hinterland faded, the watcher's sinking and gliding blocks among them –
//! then the FSN view's light cones and the search beams (its search fading what does not lead to a match), and last the
//! labels, the chosen road's names and the information panel ([`labels`]), and the FSN view's overview map over
//! everything.

mod frame;
mod labels;

pub(super) use frame::Frame;
pub(super) use labels::label;

use super::ground::{self, line_quad};
use super::input::hover_lines;
use super::live::{MovingIx, PaintEntry};
use super::looks::{self, Body, State};
use super::{PREFS, Scape, ScapeMode};
use crate::model;
use crate::model::vec3;
use crate::model::{Owner, Seen};
use crate::model::{P2, Poly, Projector, Side, faces};
use crate::theme::{self as sm, ScapeColors};
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::text::Painter;
use filemar_ui_base::theme::mix;
use filemar_view::view_cx::{ViewMut, ViewRead};
use gpui::App;
use gpui::{Bounds, Hitbox, Path, Pixels, Rgba, Window, point, px};

const WHITE: Rgba = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };

impl Scape {
    /// A frame: brings the scene, the camera and the hover up to date, then paints it through a [`Frame`].
    pub(crate) fn paint_frame(
        &mut self,
        vcx: &mut ViewMut<'_>,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let area = Rect::from_bounds(bounds);
        self.paint.area = area;
        vcx.core.viewport_mut().set_body(area);
        vcx.core.viewport_mut().set_origin(area.min);
        self.sync(vcx, cx);
        let moving = self.rig.tick(&mut self.stage.scene, self.drops.press(), window.modifiers().shift);
        let now = filemar_ui_base::anim::now();
        self.fx.live.on = !filemar_ui_base::anim::transitions_off(vcx.host().settings(cx));
        let changing = self.fx.live.moving(now);
        let mode = ScapeMode::ruling(vcx.core.mode());
        let map_on = mode == ScapeMode::Fsn && PREFS.get(&vcx.host().settings(cx).views).map;
        self.fsn.map.layout(map_on, &self.stage.scene, area);
        let pointer = vcx.core.pointer().pos;
        let over = hitbox.is_hovered(window) && !self.fsn.map.contains(pointer);
        if !over {
            self.hover.set_hovered(None);
            self.fx.roads.under = None;
        } else if moving {
            // The landscape moves under a resting pointer.
            self.hover.set_hovered(self.pick(pointer));
            let pr = self.paint.projector(&self.rig.camera);
            let free = self.hover.hovered().is_none();
            self.fx.roads.under = hover_lines(&self.stage.scene, &pr, mode, pointer, free);
        }
        let colors = ScapeColors::new(vcx.core.palette(), self.paint.daylight());
        let pr = self.paint.projector(&self.rig.camera);
        let budget =
            if filemar_ui_base::anim::software_rendering() { sm::BLOCK_BUDGET_SOFTWARE } else { sm::BLOCK_BUDGET };
        let mut visible = std::mem::take(&mut self.paint.visible);
        let mut order = std::mem::take(&mut self.paint.order);
        let mut labels = std::mem::take(&mut self.paint.labels);
        let mut signs = std::mem::take(&mut self.paint.signs);
        let mut cones = std::mem::take(&mut self.paint.cones);
        model::visible_blocks(&self.stage.scene, &pr, sm::DRAW_DISTANCE, budget, &mut visible);
        order.clear();
        order.extend(visible.iter().map(|s| Seen { what: PaintEntry::Block(s.what), dist: s.dist }));
        let camera = self.rig.camera;
        let key = self.key(&vcx.read());
        let f = Frame {
            stage: &self.stage,
            survey: &self.survey,
            rig: &self.rig,
            paint: &self.paint,
            fx: &self.fx,
            fsn: &self.fsn,
            hover: &self.hover,
            drops: &self.drops,
            picked: &self.picked,
            key,
            mode,
        };
        let read = vcx.read();
        let mut painter = Painter::new(window, cx);
        painter.clipped(area, |pt| {
            ground::sky_and_ground(pt, &pr, &camera, area, &colors);
            // Geometry in layers: inside one, GPUI keeps the painting order without working out overlaps one by one
            // (most of a primitive's cost), but paints all its rectangles before its paths. So the ground's lines and
            // the platforms come first, then the files: small (far) ones as rectangles under the near ones' paths.
            let platforms = visible.partition_point(|v| f.stage.scene[v.what].is_platform());
            if changing {
                f.fx.live.entries(&mut order, platforms, camera.pos, now);
            }
            pt.window.paint_layer(area.bounds(), |window| {
                ground::grid(window, &pr, &camera, &colors);
                let (roads, scene) = (&f.fx.roads, &f.stage.scene);
                let lit = ground::Lit {
                    hovered: roads.under.and_then(|l| l.road()),
                    chosen: roads.chosen,
                    trail: &f.fx.trail.lines,
                    found: &f.fx.beams.wires,
                    way: roads.under.and_then(|l| l.wire()).map_or(&[][..], |m| scene.way(&scene[m])),
                };
                ground::links(window, &pr, scene, lit, &colors);
                f.paint_blocks(&read, window, &pr, &order[..platforms], &colors);
            });
            pt.window.paint_layer(area.bounds(), |window| {
                f.paint_blocks(&read, window, &pr, &order[platforms..], &colors);
            });
            pt.window.paint_layer(area.bounds(), |window| {
                f.paint_cones(&read, window, &pr, &visible, &mut cones, &colors);
                f.paint_beams(window, &pr, &colors);
            });
            f.paint_labels(&read, pt, &pr, &visible, &mut labels, &colors);
            f.paint_road_labels(&read, pt, &pr, &mut signs, &colors);
            f.paint_map(&read, pt, &colors);
            f.paint_info(&read, pt, area, &colors);
        });
        (self.paint.visible, self.paint.order, self.paint.labels) = (visible, order, labels);
        (self.paint.signs, self.paint.cones) = (signs, cones);
        if moving || changing {
            filemar_ui_base::anim::request_frame(window, cx);
        }
    }
}

impl Frame<'_> {
    fn paint_blocks(
        &self,
        vcx: &ViewRead<'_>,
        window: &mut Window,
        pr: &Projector,
        order: &[Seen<PaintEntry>],
        c: &ScapeColors,
    ) {
        let eye = pr.eye();
        let mut poly = Poly::default();
        let focus = if vcx.core.viewport().keyboard_focus() { vcx.core.sel().cursor() } else { None };
        let now = filemar_ui_base::anim::now();
        let fsn = self.mode.shows_states();
        for &Seen { what, dist } in order {
            let b = match what {
                PaintEntry::Block(b) => b,
                PaintEntry::Moving(ix) => {
                    self.paint_live_block(window, pr, ix, dist, c, now, &mut poly);
                    continue;
                }
            };
            let block = &self.stage.scene[b];
            let state = if fsn { self.state(vcx, block, c) } else { State::PLAIN };
            let (selected, focused, faded_out) = match block.owner {
                Owner::Row(row) => {
                    let item = vcx.core.shown().view()[row];
                    let it = vcx.core.listing().item(item);
                    (vcx.core.sel().is_selected(item), focus == Some(item), vcx.fade(item, it) < 1.0)
                }
                Owner::Node(n) => (self.picked.contains(&n), false, false),
                Owner::Root | Owner::Behind(_) => (false, false, false),
            };
            let mut base = state.material.unwrap_or_else(|| self.color(block.look, block.patina, c));
            let mut sides = state.sides;
            // Every change of the color below applies to a pedestal's colored sides alike.
            let mut tint = |to: Rgba, amount: f32, base: &mut Rgba| {
                *base = mix(*base, to, amount);
                if let Some(s) = &mut sides {
                    *s = mix(*s, to, amount);
                }
            };
            if matches!(block.owner, Owner::Behind(_)) {
                tint(c.horizon, sm::HINTERLAND_FADE, &mut base);
            }
            // The platform a drag hovers over rises towards the pointer; a new block grows out of its platform.
            let mut aabb = block.aabb;
            let grown = self.fx.live.grown(b, now);
            if grown < 1.0 {
                aabb.max.y = aabb.min.y + (aabb.max.y - aabb.min.y) * grown.max(0.02);
            }
            if self.drops.is_drop(b) {
                aabb.max.y += sm::DROP_RISE;
                tint(c.accent, 0.5, &mut base);
            }
            // In the FSN view a light cone marks the selection: the box is only lit by it.
            if selected {
                if fsn { tint(WHITE, sm::CONE_LIT, &mut base) } else { tint(c.accent, 0.6, &mut base) }
            }
            if self.hover.is_hovered(b) {
                tint(WHITE, 0.2, &mut base);
            }
            // The FSN view shows hidden and cut items by their bodies instead.
            if faded_out && state.body == Body::Solid {
                tint(c.horizon, 0.45, &mut base);
            }
            if self.search_faded(b) {
                tint(c.horizon, sm::SEARCH_FADE, &mut base);
            }
            // A small block is two rectangles (its body and its top) instead of three sides: at a few pixels the
            // shapes look the same, and rectangles cost GPUI a fraction of a path.
            let marked = selected || focused || self.hover.is_hovered(b);
            if !marked
                && !block.is_platform()
                && pr.pixels(aabb.radius() * 2.0, dist) < sm::DETAIL_PIXELS
                && pr.outline(&aabb, &mut poly)
            {
                let side = sm::fog(sm::shade(base, sm::side_light(Side::Front)), c.horizon, dist);
                let body = bounding(poly.points());
                let (lo, hi) = (aabb.min, aabb.max);
                let top =
                    [vec3(lo.x, hi.y, lo.z), vec3(hi.x, hi.y, lo.z), vec3(hi.x, hi.y, hi.z), vec3(lo.x, hi.y, hi.z)];
                // The top is the body's upper border: one primitive per block instead of two (the overview of a
                // large folder is thousands of them, and GPUI's cost is per primitive).
                let top_h = if eye.y > hi.y && pr.polygon(&top, &mut poly) {
                    (bounding(poly.points()).bottom() - body.top()).clamp(0.0, body.height())
                } else {
                    0.0
                };
                looks::small(window, body.bounds(), top_h, side, sm::fog(base, c.horizon, dist), state.body);
                continue;
            }
            if fsn {
                self.paint_rings(vcx, window, pr, &aabb, block.is_platform(), state.tags, dist, c, &mut poly);
            }
            if state.body == Body::Wire {
                looks::wire(window, pr, &aabb, sm::fog(base, c.horizon, dist));
            } else {
                faces(&aabb, eye, |quad, side| {
                    if !pr.polygon(&quad, &mut poly) {
                        return;
                    }
                    let color = match sides {
                        Some(s) if side != Side::Top => s,
                        _ => base,
                    };
                    let color = sm::fog(sm::shade(color, sm::side_light(side)), c.horizon, dist);
                    looks::face(window, poly.points(), color, state.body);
                    if (selected || focused) && !fsn {
                        outline(window, poly.points(), if focused { 2.0 } else { 1.0 }, c.accent);
                    }
                });
            }
            if state.denied {
                looks::rim(window, pr, &aabb, dist, c, &mut poly);
            }
            if block.is_platform() {
                if state.body == Body::Solid {
                    self.paint_shadows(window, pr, b, aabb.max.y, c);
                }
                if fsn {
                    self.paint_ragged(window, pr, b, &aabb, dist, c, &mut poly);
                }
            }
        }
    }

    /// The sinking or gliding block `ix`, fogged like the others; a sinking one fades as it goes.
    #[allow(
        clippy::too_many_arguments,
        reason = "a paint helper gets each value it draws with; a struct for one call site would add nothing"
    )]
    fn paint_live_block(
        &self,
        window: &mut Window,
        pr: &Projector,
        ix: MovingIx,
        dist: f32,
        c: &ScapeColors,
        now: f64,
        poly: &mut Poly,
    ) {
        let Some(live) = self.fx.live.block(ix, now) else { return };
        let base = mix(self.color(live.look, live.patina, c), c.horizon, live.fade * 0.8);
        faces(&live.aabb, pr.eye(), |quad, side| {
            if pr.polygon(&quad, poly) {
                fill(window, poly.points(), sm::fog(sm::shade(base, sm::side_light(side)), c.horizon, dist));
            }
        });
    }
}

fn pp(p: P2) -> gpui::Point<Pixels> {
    point(px(p[0]), px(p[1]))
}

/// The screen rectangle around `pts`.
fn bounding(pts: &[P2]) -> Rect {
    let (mut lo, mut hi) = (v2(f32::MAX, f32::MAX), v2(f32::MIN, f32::MIN));
    for p in pts {
        (lo.x, lo.y, hi.x, hi.y) = (lo.x.min(p[0]), lo.y.min(p[1]), hi.x.max(p[0]), hi.y.max(p[1]));
    }
    Rect::from_min_max(lo, hi)
}

/// A convex polygon as one path (a triangle fan).
pub(super) fn fill(window: &mut Window, pts: &[P2], color: Rgba) {
    let mut path = Path::new(pp(pts[0]));
    for &p in &pts[1..] {
        path.line_to(pp(p));
    }
    window.paint_path(path, color);
}

pub(super) fn outline(window: &mut Window, pts: &[P2], width: f32, color: Rgba) {
    let mut path = None;
    for i in 0..pts.len() {
        line_quad(&mut path, pts[i], pts[(i + 1) % pts.len()], width);
    }
    ground::paint(window, path, color);
}

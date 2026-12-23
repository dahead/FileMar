//! The lifts and springs: where each cabin is this frame ([`Cabins`]: it waits at the storey the character is at and
//! follows them there quickly), and their picture: a dark shaft cut through ground and tunnels with rails at its sides,
//! a rope from the wheel at the top, the open cabin in the colors of what the platforms are made of, and the spring with its
//! pad, pressed together while it waits and stretched while it throws the character.

use super::material::{LiftColors, Material};
use super::render::{Canvas, Scene, fill, put};
use crate::model::{Body, Cabin, Level, Lift, Spring, TILE_PX};
use filemar_ui_base::geom::V2;
use filemar_view::art::{mix, scale};

const T: f32 = TILE_PX as f32;
/// How fast a cabin follows to another storey (per second; higher is quicker), how near it counts as there (tiles),
/// and the longest time one frame moves it (seconds).
const FOLLOW: f32 = 16.0;
const THERE: f32 = 0.03;
const STEP_MAX: f32 = 0.05;
/// How high the shaft rises over its top stop, and the cabin over its floor (pixels).
const HEADROOM: i32 = 40;
const CABIN_H: i32 = 34;
/// How far the rails and the cabin's posts stand inside the shaft, how wide each is, and how thick the cabin's floor
/// and roof are (pixels).
const RAIL_IN: i32 = 2;
const RAIL_W: i32 = 2;
const POST_IN: i32 = 6;
const POST_W: i32 = 2;
const FLOOR_H: i32 = 4;
const ROOF_H: i32 = 3;
/// Every how many pixels a rail is bolted to the wall, and the half width of the rope's wheel.
const BOLT_EVERY: i32 = 12;
const WHEEL: i32 = 4;
/// How dark the shaft and the cabin's inside are against what lies behind them.
const SHAFT_SHADE: f32 = 0.35;
const CABIN_SHADE: f32 = 0.25;
/// The spring: half its pad's width, the pad's height, the height of its coils pressed together and stretched, and
/// half their width (pixels).
const PAD_HALF: i32 = 10;
const PAD_H: i32 = 3;
const PRESSED: i32 = 8;
const STRETCHED: i32 = 16;
const COIL_HALF: i32 = 6;

const EDGE: u32 = 0xFF1B1E24;
const BLACK: u32 = 0xFF000000;
const STEEL: u32 = 0xFF9AA2AE;
const ROPE: u32 = 0xFFC8B48A;
const PAD: u32 = 0xFFE0483C;

/// The height of each section's cabin this frame (tiles; none: no lift there), and when they last moved.
#[derive(Default)]
pub(crate) struct Cabins {
    heights: Vec<Option<f32>>,
    moved: Option<f64>,
}

impl Cabins {
    /// Moves the cabins of `level` on to the frame at `now`, `at_once` without a ride; returns whether one is still
    /// on its way.
    pub(super) fn follow(&mut self, level: &Level, body: &Body, now: f64, at_once: bool) -> bool {
        let dt = self.moved.map_or(1.0 / 60.0, |t| ((now - t) as f32).clamp(0.0, STEP_MAX));
        let share = 1.0 - (-FOLLOW * dt).exp();
        let mut moving = false;
        self.heights.resize(level.sections.len(), None);
        for (height, section) in self.heights.iter_mut().zip(&level.sections) {
            *height = section.lift.as_ref().map(|lift| match (body.cabin(lift), *height) {
                (Cabin::Waiting(goal), Some(at)) if !at_once && (goal - at).abs() > THERE => {
                    moving = true;
                    at + (goal - at) * share
                }
                (Cabin::Waiting(goal) | Cabin::Aboard(goal), _) => goal,
            });
        }
        self.moved = moving.then_some(now);
        moving
    }
}

/// Paints the lifts and springs in view with the camera at `cam`.
pub(super) fn paint(c: &mut Canvas, s: &Scene, cam: V2) {
    let seen = |x0: f32, x1: f32| x1 * T >= cam.x && x0 * T <= cam.x + c.w as f32;
    let sections = s.level.sections.iter().zip(&s.cabins.heights);
    let lifts = sections.filter_map(|(section, height)| Some((section.lift.as_ref()?, (*height)?)));
    let lifts: Vec<_> = lifts.filter(|(lift, _)| seen(lift.shaft.x0, lift.shaft.x1)).collect();
    let springs = s.level.sections.iter().filter_map(|section| section.spring.as_ref());
    let springs: Vec<_> = springs.filter(|spring| seen(spring.slot.x0, spring.slot.x1)).collect();
    for (lift, height) in lifts {
        paint_lift(c, s, cam, lift, height);
    }
    for spring in springs {
        paint_spring(c, s, cam, spring);
    }
}

fn paint_lift(c: &mut Canvas, s: &Scene, cam: V2, lift: &Lift, height: f32) {
    let (x0, x1) = ((lift.shaft.x0 * T - cam.x).round() as i32, (lift.shaft.x1 * T - cam.x).round() as i32);
    let row = |y: f32| (y * T - cam.y).round() as i32;
    let (top, bottom, floor) = (row(lift.top()) - HEADROOM, row(lift.bottom()), row(height));
    let middle = i32::midpoint(x0, x1);
    let LiftColors { rail, frame, floor: planks } = Material::of(&s.theme).lift(&s.theme);
    shade(c, (x0, top), (x1, bottom), SHAFT_SHADE);
    for x in [x0 + RAIL_IN, x1 - RAIL_IN - RAIL_W] {
        fill(c, x, top, x + RAIL_W, bottom, |_, _| rail);
        // Counted from the shaft's top, so the bolts stay on the rail while the camera moves.
        for y in (top..bottom).step_by(BOLT_EVERY as usize) {
            fill(c, x - 1, y, x + RAIL_W + 1, y + 2, |_, _| EDGE);
        }
    }
    // Where it stops, a mark at both sides.
    for stop in lift.stops().map(row) {
        fill(c, x0, stop, x0 + RAIL_IN + RAIL_W, stop + 2, |_, _| s.theme.slab.top);
        fill(c, x1 - RAIL_IN - RAIL_W, stop, x1, stop + 2, |_, _| s.theme.slab.top);
    }
    let roof = floor - CABIN_H;
    fill(c, middle, top, middle + 1, roof, |_, _| ROPE);
    for dy in -WHEEL..=WHEEL {
        for dx in -WHEEL..=WHEEL {
            let r = dx * dx + dy * dy;
            if r <= WHEEL * WHEEL {
                put(c, middle + dx, top + dy, if r > (WHEEL - 1) * (WHEEL - 1) || r == 0 { EDGE } else { STEEL });
            }
        }
    }
    // The cabin: open to both sides, so who stands in it is seen and walks out.
    let (left, right) = (x0 + POST_IN, x1 - POST_IN);
    shade(c, (left, roof), (right, floor), CABIN_SHADE);
    for x in [left, right - POST_W] {
        fill(c, x, roof, x + POST_W, floor, |_, _| frame);
    }
    fill(c, left - 2, roof - ROOF_H, right + 2, roof, |_, _| frame);
    fill(c, left - 2, roof - ROOF_H - 1, right + 2, roof - ROOF_H, |_, _| EDGE);
    fill(c, x0, floor, x1, floor + FLOOR_H, |_, _| planks);
    fill(c, x0, floor, x1, floor + 1, |_, _| scale(planks, 1.3));
    fill(c, x0, floor + FLOOR_H, x1, floor + FLOOR_H + 1, |_, _| EDGE);
}

fn paint_spring(c: &mut Canvas, s: &Scene, cam: V2, spring: &Spring) {
    let (x, floor) = ((spring.spot.x * T - cam.x).round() as i32, (spring.spot.y * T - cam.y).round() as i32);
    let throwing = s.launched && spring.slot.contains(s.player.x / T);
    let coils = if throwing { STRETCHED } else { PRESSED };
    // The wire runs from side to side in two turns, however far it is stretched.
    for y in 0..coils {
        let turn = (y * 2 * PRESSED / coils) % PRESSED;
        let across = if turn < PRESSED / 2 { turn } else { PRESSED - turn };
        let dx = -COIL_HALF + across * 4;
        fill(c, x + dx - 2, floor - 1 - y, x + dx + 2, floor - y, |_, _| STEEL);
        put(c, x + dx - 2, floor - 1 - y, EDGE);
    }
    let pad = floor - coils - PAD_H;
    fill(c, x - PAD_HALF, pad, x + PAD_HALF, pad + PAD_H, |_, _| PAD);
    fill(c, x - PAD_HALF, pad, x + PAD_HALF, pad + 1, |_, _| scale(PAD, 1.3));
    fill(c, x - PAD_HALF, floor - 1, x + PAD_HALF, floor, |_, _| EDGE);
}

/// Darkens the image rectangle from `(x0, y0)` to `(x1, y1)` (clipped), `k` of the way to black.
fn shade(c: &mut Canvas, (x0, y0): (i32, i32), (x1, y1): (i32, i32), k: f32) {
    for y in y0.max(0)..y1.min(c.h as i32) {
        for x in x0.max(0)..x1.min(c.w as i32) {
            let p = &mut c.px[y as usize * c.w + x as usize];
            *p = mix(*p, BLACK, k);
        }
    }
}

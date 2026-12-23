//! The folders' openings in the tunnels' walls: a round pipe's rim in the folder's own color (else a calm grey), dark
//! inside with the object of the kind of file the folder holds most of, once that is known. A link's rim sparkles, a
//! link back up has arrows around it, a folder without access a grate before it. Bubbles rise when something in the
//! folder changed this week (they stand still while nothing moves). The highlighted one has an outline in the accent
//! color.

use super::Stage;
use super::finds::FindMark;
use super::render::{Canvas, Ink, blit, put, sparkle};
use crate::model::{self, OpeningKind, TILE_PX, Target};
use filemar_fs::time::Timestamp;
use filemar_fs::tree::FileClass;
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::geom::V2;
use filemar_view::art::{mix, scale};
use filemar_view::view_cx::ViewRead;

const T: f32 = TILE_PX as f32;
/// The opening's radius, the rim's inner radius and the outline's width (pixels).
const RADIUS: f32 = 12.5;
const HOLE: f32 = 9.5;
const OUTLINE: f32 = 1.6;
/// How tall an opening is above the tunnel's floor (pixels).
pub(super) const TALL: f32 = 2.0 * RADIUS + 1.0;
/// How large the object inside is drawn against a file's own.
const INSIDE_SCALE: f32 = 0.6;

const RIM: u32 = 0xFF8A93A6;
const EDGE: u32 = 0xFF1B1E24;
const DARK: u32 = 0xFF0C0D14;
const DEEP: u32 = 0xFF1B1C28;
const GRATE: u32 = 0xFFB8BEC8;
const ARROWS: u32 = 0xFFFFB050;
const BUBBLE: u32 = 0xFFEAFFFF;
/// The bubbles over an opening, how far apart they rise and how high, and how many times a second.
const BUBBLES: u32 = 3;
const BUBBLE_STEP: f32 = 5.0;
const BUBBLE_RISE: f32 = 10.0;
const BUBBLE_PACE: f32 = 0.6;

/// An opening as drawn this frame (level pixels).
#[derive(Clone, Copy)]
pub(super) struct OpeningDraw {
    /// Its middle, and the floor under it.
    pub(crate) x: f32,
    pub(crate) floor: f32,
    /// The top of the storey it lies in, where a beam over it starts.
    pub(crate) ceiling: f32,
    pub(crate) kind: OpeningKind,
    /// The kind of file the folder holds most of, once known.
    pub(crate) holds: Option<FileClass>,
    pub(crate) bubbles: bool,
    /// Outlined in the accent color: the character stands at it, or a drag would drop into it.
    pub(crate) focused: bool,
    pub(crate) tagged: bool,
    pub(crate) alpha: f32,
    pub(crate) rim: u32,
    /// The filter's search: a beam over a match, a miss fades.
    pub(crate) find: FindMark,
    /// A number that stays with the item (when its bubbles rise).
    pub(crate) seed: u32,
}

impl Stage<'_> {
    /// The openings in view this frame, put into `out`.
    pub(super) fn opening_draws(&self, vcx: &ViewRead<'_>, out: &mut Vec<OpeningDraw>) {
        out.clear();
        let now = Timestamp::now();
        for (target, o) in self.course.level.openings_by_target() {
            let spot = self.flights.shown(vcx, o.item, o.spot);
            if !self.in_view(spot.x, model::OPENING_W) {
                continue;
            }
            let find = self.finds.mark(o.item);
            let ceiling = self.course.level.floor_over(o.spot).unwrap_or(o.spot.y - model::STOREY_H);
            out.push(OpeningDraw {
                x: spot.x * T,
                floor: spot.y * T,
                ceiling: ceiling * T,
                kind: self.opening_kind(vcx, o.item),
                holds: self.watch.main_class(vcx, o.item),
                bubbles: model::bubbles(self.watch.newest(vcx, o.item), now),
                focused: self.is_at(target) || self.drop_folder == Some(o.item),
                tagged: self.exhibits.all_selected(vcx, o.item),
                alpha: if o.hidden { 0.6 } else { 1.0 } * find.opacity(),
                rim: vcx.folder_color(o.item).map_or(RIM, |c| c.to_pixel()),
                find,
                seed: o.item.as_u32(),
            });
        }
    }

    /// Whether the character stands at `target`.
    pub(super) fn is_at(&self, target: Target) -> bool {
        self.course.at == Some(target)
    }
}

/// Paints opening `d` with the camera at `cam` at `time` (seconds); `accent` outlines the highlighted one.
pub(super) fn paint(c: &mut Canvas, d: &OpeningDraw, cam: V2, accent: u32, time: f32) {
    let (x, y) = ((d.x - cam.x).round(), (d.floor - cam.y - RADIUS - 0.5).round());
    let reach = (RADIUS + OUTLINE).ceil() as i32;
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            let r = (dx as f32).hypot(dy as f32);
            // Lit from the upper left.
            let light = 1.0 - (dx + dy) as f32 / (2.0 * RADIUS) * 0.45;
            let p = if r <= HOLE {
                if (dx as f32 - 1.0).hypot(dy as f32 - 1.0) <= HOLE - 1.5 { DEEP } else { DARK }
            } else if r <= RADIUS - 0.8 {
                scale(d.rim, light)
            } else if r <= RADIUS {
                EDGE
            } else if d.focused && r <= RADIUS + OUTLINE {
                accent
            } else {
                continue;
            };
            blend(c, x as i32 + dx, y as i32 + dy, p, d.alpha);
        }
    }
    let (px, py) = (x as i32, y as i32);
    if let (Some(class), true) = (d.holds, d.kind.can_enter()) {
        let half = super::sprites::SIZE as f32 * INSIDE_SCALE / 2.0;
        let ink = Ink { alpha: d.alpha * 0.9, ..Ink::new(accent) };
        blit(c, super::sprites::sprites().of(class), x - half, y - half, INSIDE_SCALE, ink);
    }
    match d.kind {
        OpeningKind::Pipe => {}
        OpeningKind::Gate => {
            let half = HOLE as i32;
            for k in -half..=half {
                for bar in [-6, -2, 2, 6] {
                    if (k as f32).hypot(bar as f32) <= HOLE {
                        blend(c, px + bar, py + k, GRATE, d.alpha);
                    }
                }
                if (k as f32).hypot(1.0) <= HOLE {
                    blend(c, px + k, py, GRATE, d.alpha);
                }
            }
        }
        OpeningKind::Portal => {
            for (k, (dx, dy)) in [(-9, -7), (9, -5), (-8, 7), (8, 8)].into_iter().enumerate() {
                sparkle(c, x + dx as f32, y + dy as f32, ((time * 2.5) as u32 + k as u32 + d.seed) % 3);
            }
        }
        OpeningKind::Loop => {
            // Four arrow heads on the rim, each pointing on around it.
            for (dx, dy, ax, ay) in [(0, -11, 1, 0), (11, 0, 0, 1), (0, 11, -1, 0), (-11, 0, 0, -1)] {
                for k in 0..3 {
                    for side in [-k, k] {
                        blend(
                            c,
                            px + dx + ax * (1 - k) + ay * side,
                            py + dy + ay * (1 - k) + ax * side,
                            ARROWS,
                            d.alpha,
                        );
                    }
                }
            }
        }
    }
    if d.bubbles {
        for k in 0..BUBBLES {
            let rise = (time * BUBBLE_PACE + k as f32 / BUBBLES as f32 + d.seed as f32 * 0.37).fract();
            let bx = px + ((k as f32 - 1.0) * BUBBLE_STEP) as i32;
            let by = py - 4 - (rise * BUBBLE_RISE) as i32;
            for (ox, oy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
                blend(c, bx + ox, by + oy, BUBBLE, d.alpha * (1.0 - rise));
            }
        }
    }
}

/// Puts pixel `p` at `(x, y)`, `alpha` of the way over what is there.
fn blend(c: &mut Canvas, x: i32, y: i32, p: u32, alpha: f32) {
    if x >= 0 && y >= 0 && (x as usize) < c.w && (y as usize) < c.h {
        let under = c.px[y as usize * c.w + x as usize];
        put(c, x, y, if alpha >= 1.0 { p } else { mix(under, p, alpha.max(0.0)) });
    }
}
